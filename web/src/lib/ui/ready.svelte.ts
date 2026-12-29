/**
 * False until the page's script runs. Until then a button can't do anything, and a form would be
 * sent the plain way and lose what was typed. So controls wait for this, without looking different.
 * The first page sets it, in `routes/+layout.svelte`.
 */
export const ready = $state({ now: false });
