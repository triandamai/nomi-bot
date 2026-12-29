import { expect, test } from 'vitest';
import { Refused } from '#lib/api/client.ts';
import { send, type FileServer } from './send.ts';

const PART = 10;

/** A server and storage that remember what arrived. */
class Fake implements FileServer {
	arrived = new Map<number, number>();
	puts: number[] = [];
	finished = 0;
	/** What goes wrong, one after the other. */
	troubles: (string | null)[] = [];
	fullFor = 0;

	async upload({ parts }: { parts: Uint8Array[] }) {
		const missing = parts.map((_, at) => at + 1).filter((number) => !this.arrived.has(number));
		return missing.map((number) => ({ number, url: String(number) }));
	}
	async finish() {
		this.finished++;
	}
	async put(url: string, _md5: string, bytes: Blob, sent: (bytes: number) => void) {
		const trouble = this.troubles.shift();
		if (trouble) throw new Refused(trouble);
		this.puts.push(Number(url));
		sent(bytes.size);
		this.arrived.set(Number(url), bytes.size);
	}
}

const run = (server: Fake, file: Blob, signal = new AbortController().signal) => {
	const percents: number[] = [];
	const work = send({ id: 'x', file, partSize: PART, server, signal, progress: (percent) => percents.push(percent), pause: async () => {} });
	return { work, percents };
};
const film = new Blob([new Uint8Array(25)]);

test('every part arrives once, and then it finishes', async () => {
	const server = new Fake();
	const { work, percents } = run(server, film);
	await work;
	expect([...server.arrived].sort()).toEqual([[1, 10], [2, 10], [3, 5]]);
	expect(server.finished).toBe(1);
	expect(percents[0]).toBe(0);
	expect(Math.max(...percents)).toBe(99);
	expect(percents).toEqual([...percents].sort((a, b) => a - b));
});

test('after losing the connection only the rest is sent', async () => {
	const server = new Fake();
	server.troubles = [null, 'offline', 'offline', 'offline'];
	await run(server, film).work;
	expect(server.puts.sort()).toEqual([1, 2, 3]);
	expect(server.finished).toBe(1);
});

test('a link that storage refuses is asked for again, but not forever', async () => {
	const server = new Fake();
	server.troubles = ['link_refused', null, null, null];
	await run(server, film).work;
	expect(server.finished).toBe(1);

	const never = new Fake();
	never.troubles = Array(100).fill('link_refused');
	await expect(run(never, film).work).rejects.toMatchObject({ key: 'upload_failed' });
});

test('what the server refuses is not tried again', async () => {
	const server = new Fake();
	server.finish = async () => {
		throw new Refused('deleted');
	};
	await expect(run(server, film).work).rejects.toMatchObject({ key: 'deleted' });
});

test('stopping it stops everything', async () => {
	const server = new Fake();
	const stop = new AbortController();
	stop.abort();
	await expect(run(server, film, stop.signal).work).rejects.toMatchObject({ key: 'stopped' });
	expect(server.puts).toEqual([]);
});

test('a file that changed on the computer is noticed', async () => {
	const gone = new Blob([new Uint8Array(25)]);
	gone.slice = () => {
		const part = new Blob();
		part.arrayBuffer = async () => {
			throw new DOMException('gone', 'NotReadableError');
		};
		return part;
	};
	await expect(run(new Fake(), gone).work).rejects.toMatchObject({ key: 'file_unreadable' });
});
