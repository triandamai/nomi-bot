import { createContext } from 'svelte';

/** Changes from elsewhere, for whatever is on screen. */
export interface LiveUpdates {
	readonly online: boolean;
	/** Runs when something in a workspace may have changed. */
	listen(listener: () => void): () => void;
}

export const [useLive, setLive] = createContext<LiveUpdates>();
