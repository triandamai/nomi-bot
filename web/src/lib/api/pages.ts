const LARGEST = 1000;

/** Everything there is, up to a sensible number. `more` says that some were left out. */
export async function allPages<T extends { id: string }>(page: (afterId?: string) => Promise<{ items: T[]; more: boolean }>) {
	const items: T[] = [];
	for (;;) {
		const next = await page(items.at(-1)?.id);
		items.push(...next.items);
		if (!next.more || next.items.length === 0) return { items, more: false };
		if (items.length >= LARGEST) return { items, more: true };
	}
}
