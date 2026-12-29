import { createContext } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { Refused, type Client } from '#lib/api/client.ts';
import { newId } from '#lib/id.ts';
import type { FileLimits, Files, StoredFile } from '$proto/files_pb.ts';
import { base64 } from './md5.ts';
import { previewOf } from './preview.ts';
import { put, send } from './send.ts';

/** What files are attached to. */
export interface Owner {
	workspaceId: string;
	/** Such as `notes`. */
	feature: string;
	id: string;
}

export interface Upload {
	id: string;
	owner: Owner;
	file: File;
	/** Null until it's this one's turn. */
	percent: number | null;
	/** The key of what went wrong. */
	problem: string | null;
	/** To show while it isn't on the server. */
	picture: string | null;
}

type Server = Pick<Client<typeof Files>, 'create' | 'upload' | 'finish'>;

/** Files on their way, one after the other. They keep going while other pages of the app are open. */
export class Uploads {
	#all = new SvelteMap<string, Upload>();
	#stops = new Map<string, AbortController>();
	#line: Promise<unknown> = Promise.resolve();
	#partSize = 0;
	#hurry = () => {};

	constructor(
		private server: Server,
		private arrived: (file: StoredFile) => void,
	) {}

	of(ownerId: string): Upload[] {
		return [...this.#all.values()].filter(({ owner }) => owner.id === ownerId);
	}

	/** Closing the page would lose something. */
	get busy(): boolean {
		return [...this.#all.values()].some(({ problem }) => problem === null);
	}

	/** Gives the reason for one that can't be sent, which doesn't stop the others. */
	add(files: File[], owner: Owner, there: number, limits: FileLimits): string | null {
		this.#partSize = limits.partSize;
		let refused: string | null = null;
		const now = Date.now();
		for (const [at, file] of files.entries()) {
			if (file.size === 0) refused = 'file_empty';
			else if (file.size > limits.largestFile) refused = 'file_too_large';
			else if (there >= limits.mostPerOwner) refused = 'too_many_files';
			else {
				there++;
				// Ids of the same millisecond sort at random.
				const id = newId(now + at);
				this.#all.set(id, { id, owner, file, percent: null, problem: null, picture: null });
				this.#queue(id);
			}
		}
		return refused;
	}

	retry(id: string) {
		if (!this.#all.get(id)?.problem) return;
		this.#change(id, { problem: null, percent: null });
		this.#queue(id);
	}

	/** Also ends sending it. */
	forget(id: string) {
		this.#stops.get(id)?.abort();
		this.#all.delete(id);
	}

	/** The connection is back. */
	hurry() {
		this.#hurry();
	}

	stop() {
		for (const id of [...this.#all.keys()]) this.forget(id);
	}

	#change(id: string, change: Partial<Upload>) {
		const now = this.#all.get(id);
		if (now) this.#all.set(id, { ...now, ...change });
	}

	#queue(id: string) {
		const stop = new AbortController();
		this.#stops.set(id, stop);
		this.#line = this.#line.then(() => this.#send(id, stop.signal));
	}

	async #send(id: string, signal: AbortSignal) {
		const upload = this.#all.get(id);
		if (!upload || signal.aborted) return;
		const { file, owner } = upload;
		try {
			const preview = await previewOf(file);
			if (preview) this.#change(id, { picture: `data:image/jpeg;base64,${toText(preview)}` });
			await this.#untilOnline(signal, () =>
				this.server.create({
					id,
					workspaceId: owner.workspaceId,
					ownerFeature: owner.feature,
					ownerId: owner.id,
					name: file.name,
					type: file.type,
					size: BigInt(file.size),
				}),
			);
			let done: StoredFile | undefined;
			await send({
				id,
				file,
				partSize: this.#partSize,
				signal,
				server: {
					upload: async (request) => (await this.server.upload(request)).parts,
					finish: async (id) => (done = await this.server.finish({ id, preview: preview ?? undefined })),
					put,
				},
				progress: (percent) => this.#change(id, { percent }),
				pause: (ms) => this.#pause(ms, signal),
			});
			if (done) this.arrived(done);
			this.#all.delete(id);
		} catch (error) {
			if (signal.aborted) return;
			this.#change(id, { problem: error instanceof Refused ? error.key : 'other' });
		} finally {
			if (this.#stops.get(id)?.signal === signal) this.#stops.delete(id);
		}
	}

	async #untilOnline(signal: AbortSignal, work: () => Promise<unknown>) {
		for (let wait = 1000; ; wait = Math.min(wait * 2, 15_000)) {
			try {
				return await work();
			} catch (error) {
				if (signal.aborted || !(error instanceof Refused) || error.key !== 'offline') throw error;
				await this.#pause(wait, signal);
			}
		}
	}

	#pause(ms: number, signal: AbortSignal): Promise<void> {
		return new Promise((done) => {
			const timer = setTimeout(done, ms);
			this.#hurry = () => {
				clearTimeout(timer);
				done();
			};
			signal.addEventListener('abort', this.#hurry, { once: true });
		});
	}
}

/** `btoa` only takes so many letters at once. */
function toText(bytes: Uint8Array): string {
	let text = '';
	// A multiple of 3, so that the pieces fit together.
	for (let at = 0; at < bytes.length; at += 30_000) text += base64(bytes.subarray(at, at + 30_000));
	return text;
}

export const [useUploads, setUploads] = createContext<Uploads>();
