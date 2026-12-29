import { expect, test } from 'vitest';
import { refresher } from './refresher.ts';

function pages() {
	let open: (() => void) | undefined;
	let opening: Promise<void> | undefined;
	const loaded: string[] = [];
	const during: (() => void)[] = [];
	const made = refresher({
		opening: () => opening,
		reload: async (what) => {
			loaded.push(what);
			await Promise.resolve();
			during.shift()?.();
		},
	});
	return {
		loaded,
		during,
		refresh: made.refresh,
		start: () => (opening = new Promise((done) => (open = done))),
		finish: () => {
			opening = undefined;
			made.opened();
			open?.();
		},
	};
}
const moment = () => new Promise((done) => setTimeout(done, 5));

test('loads once when no page is opening', async () => {
	const { refresh, loaded } = pages();
	await refresh('live:changes');
	expect(loaded).toEqual(['live:changes']);
});

test('waits for the page that is opening', async () => {
	const { refresh, loaded, start, finish } = pages();
	start();
	const done = refresh('live:changes');
	await moment();
	expect(loaded).toEqual([]);
	finish();
	await done;
	expect(loaded).toEqual(['live:changes']);
});

test('loads again when a page opened in between, or started to', async () => {
	const { refresh, loaded, during, start, finish } = pages();
	during.push(
		() => {
			start();
			finish();
		},
		() => {
			start();
			setTimeout(finish, 5);
		},
	);
	await refresh('live:changes');
	expect(loaded).toHaveLength(3);
});
