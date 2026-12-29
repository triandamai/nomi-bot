import { createContext } from 'svelte';

/** The few words the components say themselves. The root layout gives them in the right language. */
export interface UiWords {
	back: string;
	close: string;
	showPassword: string;
	hidePassword: string;
}

export const [uiWords, setUiWords] = createContext<UiWords>();
