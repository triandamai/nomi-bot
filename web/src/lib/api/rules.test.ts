import { expect, test } from 'vitest';

const everything = Object.entries(
	import.meta.glob(['/src/**/*.{svelte,ts}', '!/src/**/*.test.ts'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>,
);

test('pages load again with refresh, since invalidate can lose a change while a page opens', () => {
	expect(everything.length).toBeGreaterThan(50);
	const direct = everything.filter(([, text]) => /import \{[^}]*\binvalidate\b[^}]*\} from '\$app\/navigation'/.test(text)).map(([path]) => path);
	expect(direct).toEqual(['/src/lib/api/refresh.ts']);
});
