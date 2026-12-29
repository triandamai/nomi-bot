import { create } from '@bufbuild/protobuf';
import { expect, test, vi } from 'vitest';
import { Refused } from '#lib/api/client.ts';
import { FileLimitsSchema, StoredFileSchema, UploadLinksSchema, type StoredFile } from '$proto/files_pb.ts';
import { Uploads } from './uploads.svelte.ts';

const limits = create(FileLimitsSchema, { on: true, largestFile: 100n, partSize: 10, mostPerOwner: 3 });
const owner = { workspaceId: 'w', feature: 'notes', id: 'n' };
const file = (name: string, size = 5) => new File([new Uint8Array(size)], name);

function setup() {
	const done: StoredFile[] = [];
	const created: string[] = [];
	const troubles: (string | null)[] = [];
	const server = {
		create: async (request: { name?: string }) => {
			const trouble = troubles.shift();
			if (trouble) throw new Refused(trouble);
			created.push(request.name!);
			return create(StoredFileSchema, {});
		},
		// Everything arrived before, so nothing is put.
		upload: async () => create(UploadLinksSchema, {}),
		finish: async ({ id }: { id?: string }) => create(StoredFileSchema, { id, ready: true }),
	};
	return { uploads: new Uploads(server as never, (file) => done.push(file)), done, created, troubles };
}


test('files go one after the other, and one that is too large does not stop the others', async () => {
	const { uploads, done, created } = setup();
	const refused = uploads.add([file('a'), file('big', 101), file('b')], owner, 0, limits);
	expect(refused).toBe('file_too_large');
	expect(uploads.of('n').map(({ file }) => file.name)).toEqual(['a', 'b']);
	expect(uploads.of('other')).toEqual([]);
	expect(uploads.busy).toBe(true);
	await vi.waitFor(() => expect(done).toHaveLength(2));
	expect(created).toEqual(['a', 'b']);
	await vi.waitFor(() => expect(uploads.busy).toBe(false));
});

test('empty files and too many files are refused right away', () => {
	const { uploads } = setup();
	expect(uploads.add([file('a', 0)], owner, 0, limits)).toBe('file_empty');
	expect(uploads.add([file('a'), file('b')], owner, 2, limits)).toBe('too_many_files');
	expect(uploads.of('n')).toHaveLength(1);
});

test('a refused file stays with its reason, and can be sent again', async () => {
	const { uploads, done, troubles } = setup();
	troubles.push('workspace_full');
	uploads.add([file('a')], owner, 0, limits);
	await vi.waitFor(() => expect(uploads.of('n')[0]!.problem).toBe('workspace_full'));
	expect(uploads.busy).toBe(false);
	uploads.retry(uploads.of('n')[0]!.id);
	await vi.waitFor(() => expect(done).toHaveLength(1));
	expect(uploads.of('n')).toEqual([]);
});

test('without a connection it waits, and goes on when it is back', async () => {
	const { uploads, done, troubles } = setup();
	troubles.push('offline');
	uploads.add([file('a')], owner, 0, limits);
	await vi.waitFor(() => expect(troubles).toEqual([]));
	await new Promise((done) => setTimeout(done, 20));
	expect(done).toEqual([]);
	uploads.hurry();
	await vi.waitFor(() => expect(done).toHaveLength(1), { timeout: 500 });
});

test('files chosen together sort in the order they were chosen', () => {
	const { uploads } = setup();
	const many = Array.from({ length: 12 }, (_, at) => file(`file ${at}`));
	uploads.add(many, owner, 0, create(FileLimitsSchema, { ...limits, mostPerOwner: 20 }));
	const sorted = uploads.of('n').sort((a, b) => (a.id < b.id ? -1 : 1));
	expect(sorted.map(({ file }) => file.name)).toEqual(many.map(({ name }) => name));
});
