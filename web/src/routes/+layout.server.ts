import type { LayoutServerLoad } from './$types';

export const load: LayoutServerLoad = ({ locals, cookies }) => ({
	language: locals.language,
	theme: locals.theme,
	/** False while the language of the browser decides. */
	languageChosen: cookies.get('language') !== undefined,
	signedIn: locals.signedIn,
});
