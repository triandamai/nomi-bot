import { expect, test } from 'vitest';
import { allPages } from './pages.ts';

const items = (from: number, count: number) => Array.from({ length: count }, (_, i) => ({ id: `${from - i}` }));

test('pages are put together in order, each asked for after the last', async () => {
	const pages = [
		{ items: items(5, 2), more: true },
		{ items: items(3, 2), more: false },
	];
	const asked: (string | undefined)[] = [];
	const all = await allPages(async (after) => {
		asked.push(after);
		return pages.shift()!;
	});
	expect([all.items.map(({ id }) => id), all.more, asked]).toEqual([['5', '4', '3', '2'], false, [undefined, '4']]);
});

test('it stops at a thousand and says there are more', async () => {
	const all = await allPages(async () => ({ items: items(200, 200), more: true }));
	expect([all.items.length, all.more]).toEqual([1000, true]);
});

test('an empty page is the end, whatever it says', async () => {
	expect(await allPages(async () => ({ items: [], more: true }))).toEqual({ items: [], more: false });
});
