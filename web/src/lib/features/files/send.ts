import { Refused } from '#lib/api/client.ts';
import { base64, md5 } from './md5.ts';

/** What sending a file needs from the server and from storage. */
export interface FileServer {
	/** Links for the parts that haven't arrived. */
	upload(request: { id: string; parts: Uint8Array[] }): Promise<{ number: number; url: string }[]>;
	finish(id: string): Promise<unknown>;
	/** `sent` hears about more bytes. If it fails, whatever was said about this part doesn't count. */
	put(url: string, md5: string, bytes: Blob, sent: (bytes: number) => void, signal: AbortSignal): Promise<void>;
}

interface Job {
	id: string;
	file: Blob;
	partSize: number;
	server: FileServer;
	signal: AbortSignal;
	progress: (percent: number) => void;
	/** Before trying again. It ends early when the connection is back. */
	pause: (ms: number) => Promise<void>;
}

const AT_ONCE = 2;
const MOST_TRIES = 5;
const LONGEST_PAUSE = 15_000;
/** Trying again may help. */
const PASSING = new Set(['link_refused', 'file_incomplete']);

/**
 * Sends a file in parts. Storage knows which ones it has, so after an interruption only the rest is
 * sent. It keeps trying without a connection, until `signal`.
 */
export async function send({ id, file, partSize, server, signal, progress, pause }: Job): Promise<void> {
	const count = Math.ceil(file.size / partSize);
	const part = (number: number) => file.slice((number - 1) * partSize, Math.min(number * partSize, file.size));
	const stop = () => {
		if (signal.aborted) throw new Refused('stopped');
	};
	const parts: Uint8Array[] = [];
	for (let number = 1; number <= count; number++) {
		stop();
		parts.push(md5(await read(part(number))));
	}

	let highest = 0;
	const attempt = async () => {
		const missing = await server.upload({ id, parts });
		// By part, since one that breaks starts over.
		const sent = new Map(missing.map(({ number }) => [number, 0]));
		const before = file.size - missing.reduce((sum, { number }) => sum + part(number).size, 0);
		const tell = () => {
			const bytes = [...sent.values()].reduce((sum, bytes) => sum + bytes, before);
			highest = Math.max(highest, Math.min(99, Math.floor((bytes * 100) / file.size)));
			progress(highest);
		};
		tell();
		const waiting = [...missing];
		const worker = async () => {
			for (let next = waiting.shift(); next; next = waiting.shift()) {
				const { number, url } = next;
				stop();
				const more = (bytes: number) => {
					sent.set(number, sent.get(number)! + bytes);
					tell();
				};
				await server.put(url, base64(parts[number - 1]!), part(number), more, signal);
			}
		};
		const work = await Promise.allSettled(Array.from({ length: AT_ONCE }, worker));
		for (const result of work) if (result.status === 'rejected') throw result.reason;
		await server.finish(id);
	};

	let tries = 0;
	let wait = 1000;
	for (;;) {
		stop();
		try {
			return await attempt();
		} catch (error) {
			stop();
			if (!(error instanceof Refused)) throw error;
			if (PASSING.has(error.key)) {
				if (++tries >= MOST_TRIES) throw new Refused('upload_failed');
			} else if (error.key !== 'offline') throw error;
			await pause(wait);
			wait = Math.min(wait * 2, LONGEST_PAUSE);
		}
	}
}

async function read(part: Blob): Promise<Uint8Array> {
	try {
		return new Uint8Array(await part.arrayBuffer());
	} catch {
		throw new Refused('file_unreadable');
	}
}

/** Straight to storage. The only way in which a browser says how far it is. */
export const put: FileServer['put'] = (url, md5, bytes, sent, signal) =>
	new Promise((done, fail) => {
		const request = new XMLHttpRequest();
		let last = 0;
		const more = (loaded: number) => {
			sent(loaded - last);
			last = loaded;
		};
		request.upload.onprogress = ({ loaded }) => more(loaded);
		request.onload = () => {
			signal.removeEventListener('abort', abort);
			if (request.status === 200) {
				more(bytes.size);
				done();
			} else fail(new Refused(request.status >= 500 ? 'offline' : 'link_refused'));
		};
		const abort = () => request.abort();
		request.onerror = request.onabort = request.ontimeout = () => {
			signal.removeEventListener('abort', abort);
			fail(new Refused('offline'));
		};
		signal.addEventListener('abort', abort);
		request.open('PUT', url);
		request.setRequestHeader('Content-MD5', md5);
		request.send(bytes);
	});
