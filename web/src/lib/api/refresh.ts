import { afterNavigate, invalidate } from '$app/navigation';
import { navigating } from '$app/state';
import { refresher } from './refresher.ts';

const pages = refresher({
	// Fails when another page was chosen instead, and then that one is waited for.
	opening: () => navigating.complete?.catch(() => {}),
	reload: invalidate,
});

/** Call it once, in the layout around every page that refreshes. */
export const countPages = () => afterNavigate(pages.opened);

/** Loads something again, such as `live:changes`. Use it instead of `invalidate`, which can lose it. */
export const refresh = pages.refresh;
