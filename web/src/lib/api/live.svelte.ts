import type { BrokerToken } from '$proto/realtime_pb.ts';

/** `changes`: something in a workspace. `account`: the list of workspaces, or a role in one. */
export type Signal = 'changes' | 'account';

export interface Connection {
	/** Listening to everything the token allows. */
	ready: Promise<void>;
	close: () => void;
}

export interface LiveParts {
	channel: string;
	locks: { request(name: string, options: { steal?: boolean }, work: () => Promise<void>): Promise<void> };
	token: () => Promise<BrokerToken>;
	connect: (token: BrokerToken, hear: (signal: Signal) => void, lost: () => void) => Connection;
}

const LONGEST_PAUSE = 15_000;
const RENEW_EARLY = 60_000;
type Message = Signal | 'online' | 'offline' | 'hello';

/**
 * Hears that something changed, never what: the page asks the server.
 *
 * The broker knows a browser by one name and keeps one connection for it. So one tab holds the
 * connection and tells the others. That is the tab last looked at, since browsers slow down hidden ones.
 */
export class Live {
	online = $state(false);
	#channel: BroadcastChannel | undefined;
	#listeners = new Set<(signal: Signal) => void>();
	#holding = false;
	#stopped = true;
	/** Ends whatever the holder is waiting for. */
	#wake: () => void = () => {};

	constructor(private parts: LiveParts) {}

	listen(listener: (signal: Signal) => void): () => void {
		this.#listeners.add(listener);
		return () => this.#listeners.delete(listener);
	}

	start(): () => void {
		this.#stopped = false;
		this.#channel = new BroadcastChannel(this.parts.channel);
		this.#channel.onmessage = ({ data }: MessageEvent<Message>) => {
			if (data === 'hello') {
				if (this.#holding) this.#channel?.postMessage(this.online ? 'online' : 'offline');
			} else if (data === 'online' || data === 'offline') {
				if (!this.#holding) this.online = data === 'online';
			} else this.#hear(data);
		};
		this.#channel.postMessage('hello' satisfies Message);
		this.#hold(false);
		return () => {
			this.#stopped = true;
			this.#wake();
			this.#channel?.close();
		};
	}

	/** Someone looks at this tab. */
	seen() {
		if (!this.#stopped && !this.#holding) this.#hold(true);
	}

	#hold(steal: boolean) {
		let mine = true;
		this.parts.locks
			.request(this.parts.channel, steal ? { steal } : {}, async () => {
				if (this.#stopped || this.#holding) return;
				this.#holding = true;
				await this.#keep(() => mine);
				this.#holding = false;
			})
			.catch(() => {
				// Another tab took it. This one waits in line again.
				mine = false;
				this.#holding = false;
				this.#wake();
				if (!this.#stopped) this.#hold(false);
			});
	}

	async #keep(mine: () => boolean) {
		const going = () => mine() && !this.#stopped;
		let pause = 500;
		while (going()) {
			const worked = await this.#connected(going);
			if (!going()) return;
			if (worked === 'renew') continue;
			this.#say(false);
			pause = worked ? 500 : Math.min(pause * 2, LONGEST_PAUSE);
			// Everyone may be coming back at once, so spread out a little.
			await this.#wait(pause + Math.random() * 500);
		}
	}

	/** Until the connection is lost, or its token is nearly over. */
	async #connected(going: () => boolean): Promise<boolean | 'renew'> {
		let connection: Connection | undefined;
		let ready = false;
		let renew = false;
		try {
			const token = await this.parts.token();
			if (!going()) return false;
			const over = new Promise<void>((done) => {
				const lost = () => done();
				connection = this.parts.connect(
					token,
					(signal) => {
						if (!going()) return;
						this.#tell(signal);
						// The new token has the topics of a workspace that was joined.
						if (signal === 'account') {
							renew = true;
							done();
						}
					},
					lost,
				);
				this.#wake = lost;
			});
			ready = await Promise.race([connection!.ready.then(() => true), over.then(() => false)]);
			if (!ready || !going()) return false;
			this.#say(true);
			// Whatever changed before listening.
			this.#tell('changes');
			this.#tell('account');
			const left = Math.max(Number(token.expiresAtMs) - Date.now() - RENEW_EARLY, 10_000);
			const timer = setTimeout(() => {
				renew = true;
				this.#wake();
			}, Math.min(left, 2 ** 31 - 1));
			await over;
			clearTimeout(timer);
			return renew ? 'renew' : true;
		} catch {
			return ready;
		} finally {
			connection?.close();
		}
	}

	#wait(ms: number): Promise<void> {
		return new Promise((done) => {
			const timer = setTimeout(done, ms);
			this.#wake = () => {
				clearTimeout(timer);
				done();
			};
		});
	}

	/** Tries again right now, for when the network is back. */
	hurry() {
		if (this.#holding && !this.online) this.#wake();
	}

	#say(online: boolean) {
		this.online = online;
		this.#channel?.postMessage((online ? 'online' : 'offline') satisfies Message);
	}

	#tell(signal: Signal) {
		this.#channel?.postMessage(signal satisfies Message);
		this.#hear(signal);
	}

	#hear(signal: Signal) {
		for (const listener of this.#listeners) listener(signal);
	}
}
