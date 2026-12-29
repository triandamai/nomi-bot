import { reads } from '#lib/api/client.ts';
import { api } from '#lib/api/services.ts';
import { Task } from '#lib/api/task.svelte.ts';
import { Files, type FileLimits, type StoredFile } from '$proto/files_pb.ts';
import type { Owner, Uploads } from './uploads.svelte.ts';

/** What the page loaded, or null if it couldn't. */
export interface LoadedFiles {
	items: StoredFile[];
	limits: FileLimits;
}

export async function loadFiles(fetch: typeof globalThis.fetch, workspaceId: string, ownerId: string): Promise<LoadedFiles> {
	const files = reads(Files, fetch);
	const [{ items }, limits] = await Promise.all([files.list({ workspaceId, ownerId }), files.limits({})]);
	return { items, limits };
}

/** The files of one record: those the server knows, and those this page is still sending. */
export class RecordFiles {
	#items = $state.raw<StoredFile[]>([]);
	#limits = $state.raw<FileLimits | null>(null);
	/** One that was just removed. */
	removed = $state.raw<StoredFile | null>(null);
	/** The key of why something wasn't added. */
	refused = $state<string | null>(null);
	task = new Task();

	#sending = $derived.by(() => this.uploads.of(this.owner.id));
	list = $derived.by(() => {
		const here = new Set(this.#sending.map(({ id }) => id));
		const rows = [
			...this.#items.filter(({ id }) => !here.has(id)).map((stored) => ({ id: stored.id, stored, upload: null })),
			...this.#sending.map((upload) => ({ id: upload.id, stored: null, upload })),
		];
		return rows.sort((a, b) => (a.id < b.id ? -1 : 1));
	});
	canAdd = $derived(this.#limits !== null && this.#limits.on && this.list.length < this.#limits.mostPerOwner);
	largest = $derived(Number(this.#limits?.largestFile ?? 0));

	constructor(
		readonly owner: Owner,
		loaded: LoadedFiles | null,
		private uploads: Uploads,
	) {
		if (!loaded) return;
		this.#items = loaded.items;
		this.#limits = loaded.limits;
	}

	/** Something may have changed. Without a connection, what is on screen stays. */
	async refresh(): Promise<void> {
		try {
			const { workspaceId, id: ownerId } = this.owner;
			this.#items = (await reads(Files, fetch).list({ workspaceId, ownerId })).items;
		} catch {
			// It is asked again with the next change.
		}
	}

	add(files: File[]) {
		if (this.#limits) this.refused = this.uploads.add(files, this.owner, this.list.length, this.#limits);
	}

	retry(id: string) {
		this.uploads.retry(id);
	}

	remove(id: string) {
		const stored = this.#items.find((item) => item.id === id);
		return this.task.run('main', async () => {
			// The server only knows it if sending got that far.
			this.uploads.forget(id);
			if (stored) {
				await api.files.delete({ id });
				this.removed = stored;
			} else await api.files.delete({ id }).catch(() => {});
			this.#items = this.#items.filter((item) => item.id !== id);
		});
	}

	undoRemove(id: string) {
		return this.task.run('main', async () => {
			await api.files.restore({ id });
			await this.refresh();
		});
	}
}
