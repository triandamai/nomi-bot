interface Parts {
	/** Until the page that is opening is there. Nothing when none is. */
	opening: () => Promise<void> | undefined;
	reload: (what: string) => Promise<void>;
}

/**
 * While a page opens, SvelteKit drops what is loaded again, and shows what it had before.
 * So this waits for the page, and loads once more if another one opened in between.
 */
export function refresher({ opening, reload }: Parts) {
	let count = 0;
	return {
		opened: () => void count++,
		async refresh(what: string): Promise<void> {
			for (;;) {
				for (let page = opening(); page; page = opening()) await page;
				const before = count;
				await reload(what);
				if (count === before && !opening()) return;
			}
		},
	};
}
