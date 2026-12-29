import { createContext } from 'svelte';
import { en } from './en.ts';
import { id } from './id.ts';

export type Words = typeof en;
export const languages = { en, id } satisfies Record<string, Words>;
export type Language = keyof typeof languages;

const isLanguage = (text: string | undefined): text is Language => text !== undefined && Object.hasOwn(languages, text);

/** What someone chose, or what their browser asks for. */
export function pickLanguage(chosen: string | undefined, accepted: string | null): Language {
	if (isLanguage(chosen)) return chosen;
	const wanted = (accepted ?? '')
		.split(',')
		.map((part) => {
			const [name, weight] = part.trim().split(';q=');
			return { name: name!.slice(0, 2).toLowerCase(), weight: weight === undefined ? 1 : Number(weight) };
		})
		.sort((a, b) => b.weight - a.weight);
	return wanted.map(({ name }) => name).find(isLanguage) ?? 'en';
}

/** The words of the page. Read `i18n.words` where they are used, so that changing the language shows. */
export interface I18n {
	readonly language: Language;
	readonly words: Words;
	/** What to tell someone about a refused request. An unknown reason gets a general text, never the key itself. */
	reason(key: string): string;
}

export const [useI18n, setI18n] = createContext<I18n>();

export function reason(words: Words, key: string): string {
	return Object.hasOwn(words.reasons, key) ? words.reasons[key as keyof Words['reasons']] : words.reasons.other;
}
export { en } from './en.ts';
export { id } from './id.ts';
