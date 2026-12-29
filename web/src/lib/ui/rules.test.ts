import { expect, test } from 'vitest';

// The rules in DESIGN.md that a machine can check, for every style in the website.
const read = (files: Record<string, unknown>) => Object.entries(files as Record<string, string>).filter(([path]) => !path.endsWith('.test.ts'));
const everything = read(import.meta.glob(['/src/**/*.{svelte,css}', '!/src/lib/ui/tokens.css'], { query: '?raw', import: 'default', eager: true }));
const shared = read(import.meta.glob('/src/lib/ui/**/*.{svelte,ts}', { query: '?raw', import: 'default', eager: true }));

const styles = everything.map(([path, text]) => [path, path.endsWith('.css') ? text : (/<style>([\s\S]*)<\/style>/.exec(text)?.[1] ?? '')] as const);
const find = (files: readonly (readonly [string, string])[], pattern: RegExp) =>
	files.flatMap(([path, text]) => [...text.matchAll(pattern)].map((match) => `${path}: ${match[0].trim()}`));

test('colors, weights and shared sizes come from tokens', () => {
	expect(styles.length).toBeGreaterThan(20);
	expect(find(styles, /#[0-9a-f]{3,8}\b|\b(?:rgb|hsl|oklch|oklab|color)a?\([^)]*\)/gi)).toEqual([]);
	expect(find(styles, /font-weight:\s*\d+/g)).toEqual([]);
	expect(find(styles, /transition:\s*all\b|outline:\s*none/g)).toEqual([]);
});

test('spaces are multiples of 4, or 1 and 2 for hairlines and tight stacks', () => {
	const wrong = styles.flatMap(([path, text]) =>
		[...text.matchAll(/(?:^|[\s;{])((?:padding|margin|gap|row-gap|column-gap|inset)(?:-[a-z-]+)?):\s*([^;]+);/g)].flatMap(([, name, value]) =>
			[...value!.matchAll(/(\d+(?:\.\d+)?)px/g)].filter(([, size]) => Number(size) > 2 && Number(size) % 4).map(([size]) => `${path}: ${name} ${size}`),
		),
	);
	expect(wrong).toEqual([]);
});

test('shared components only show: no pages, no requests, no words of their own', () => {
	expect(shared.length).toBeGreaterThan(15);
	expect(find(shared, /from '(?:\$app|\$env|\$proto|#lib)[^']*'|\bfetch\(/g)).toEqual([]);
});

test('layers point one way: shells use blocks, blocks use primitives', () => {
	const layer = (name: string) => shared.filter(([path]) => path.includes(`/ui/${name}/`));
	expect(find(layer('primitives'), /from '[^']*(?:blocks|shells)\/[^']*'/g)).toEqual([]);
	expect(find(layer('blocks'), /from '[^']*shells\/[^']*'/g)).toEqual([]);
});

test('every shared component is on the /ds page or in a shell', () => {
	const page = everything.find(([path]) => path === '/src/routes/ds/+page.svelte')![1];
	const missing = shared
		.filter(([path]) => /\/(?:primitives|blocks)\/\w+\.svelte$/.test(path))
		.map(([path]) => path.split('/').at(-1)!)
		.filter((name) => !page.includes(`/${name}'`));
	// Spinner is what a busy button shows.
	expect(missing).toEqual(['Spinner.svelte']);
});
