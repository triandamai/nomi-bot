export const themes = ['system', 'light', 'dark'] as const;
export type Theme = (typeof themes)[number];
export const pickTheme = (chosen: string | undefined): Theme => themes.find((theme) => theme === chosen) ?? 'system';

/** Something this browser remembers, such as the theme. The website reads it when it makes a page. */
export function remember(name: 'theme' | 'language' | 'workspace', value: string | null) {
	const secure = location.protocol === 'https:' ? '; secure' : '';
	const age = value === null ? 0 : 365 * 24 * 60 * 60;
	document.cookie = `${name}=${value ?? ''}; path=/; max-age=${age}; samesite=lax${secure}`;
}
