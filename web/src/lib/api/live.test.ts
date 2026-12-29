import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { Live, type Connection, type Signal } from './live.svelte.ts';

/** Locks as browsers have them, shared by the tabs of a test. */
function locks() {
	let holder: { lose: (why: unknown) => void } | null = null;
	const waiting: (() => void)[] = [];
	const next = () => {
		holder = null;
		waiting.shift()?.();
	};
	return {
		request(_name: string, options: { steal?: boolean }, work: () => Promise<void>): Promise<void> {
			return new Promise((resolve, reject) => {
				const start = () => {
					const me = { lose: reject };
					holder = me;
					void work().then(() => {
						resolve();
						if (holder === me) next();
					});
				};
				if (options.steal && holder) {
					holder.lose(new Error('stolen'));
					start();
				} else if (holder) waiting.push(start);
				else start();
			});
		},
	};
}

function world() {
	const shared = locks();
	const open: { closed: boolean; hear: (signal: Signal) => void; drop: () => void }[] = [];
	const channel = `live-${Math.random()}`;
	const tab = () => {
		const heard: Signal[] = [];
		const live = new Live({
			channel,
			locks: shared,
			token: async () => ({ expiresAtMs: BigInt(Date.now() + 3_600_000) }) as never,
			connect: (_token, hear, lost): Connection => {
				const connection = { closed: false, hear, drop: lost };
				open.push(connection);
				return { ready: Promise.resolve(), close: () => void (connection.closed = true) };
			},
		});
		live.listen((signal) => heard.push(signal));
		return { live, heard };
	};
	return { tab, open, connected: () => open.filter((connection) => !connection.closed) };
}
const settle = () => vi.advanceTimersByTimeAsync(50);

beforeEach(() => void vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] }));
afterEach(() => void vi.useRealTimers());
const messages = () => vi.waitFor(() => new Promise((done) => setImmediate(done)));

test('the tabs of a browser share one connection and all hear', async () => {
	const { tab, open, connected } = world();
	const [first, second] = [tab(), tab()];
	const stop = [first.live.start(), second.live.start()];
	await settle();
	await messages();
	expect(connected()).toHaveLength(1);
	first.heard.length = second.heard.length = 0;
	open[0]!.hear('changes');
	await messages();
	expect([first.heard, second.heard]).toEqual([['changes'], ['changes']]);
	expect([first.live.online, second.live.online]).toEqual([true, true]);
	stop.forEach((end) => end());
});

test('when that tab closes, another takes over and catches up', async () => {
	const { tab, connected } = world();
	const [first, second] = [tab(), tab()];
	const end = first.live.start();
	const endSecond = second.live.start();
	await settle();
	await messages();
	second.heard.length = 0;
	end();
	await settle();
	expect(connected()).toHaveLength(1);
	expect(second.heard).toEqual(['changes', 'account']);
	endSecond();
});

test('the tab someone looks at takes the connection', async () => {
	const { tab, open, connected } = world();
	const [first, second] = [tab(), tab()];
	const stop = [first.live.start(), second.live.start()];
	await settle();
	second.live.seen();
	await settle();
	expect([connected().length, open[0]!.closed]).toEqual([1, true]);
	stop.forEach((end) => end());
	await settle();
	expect(connected()).toHaveLength(0);
});

test('a lost connection is made again, and says so meanwhile', async () => {
	const { tab, open, connected } = world();
	const only = tab();
	const end = only.live.start();
	await settle();
	only.heard.length = 0;
	open[0]!.drop();
	await settle();
	expect(only.live.online).toBe(false);
	await vi.advanceTimersByTimeAsync(3_000);
	expect([only.live.online, connected().length]).toEqual([true, 1]);
	expect(only.heard).toEqual(['changes', 'account']);
	end();
});
