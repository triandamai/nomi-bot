import { expect, test } from 'vitest';
import { en, id, pickLanguage, reason } from './index.ts';

test('the language is the chosen one, then what the browser prefers, then English', () => {
	expect(pickLanguage('id', 'en')).toBe('id');
	expect(pickLanguage('xx', 'id-ID,id;q=0.9,en;q=0.8')).toBe('id');
	expect(pickLanguage(undefined, 'fr;q=0.9, en;q=0.2, id;q=0.5')).toBe('id');
	expect(pickLanguage(undefined, 'fr')).toBe('en');
	expect(pickLanguage('constructor', null)).toBe('en');
});

test('an unknown reason never shows its key', () => {
	expect(reason(en, 'offline')).toContain('offline');
	for (const key of ['pool_timeout', 'constructor', '']) expect(reason(id, key)).toBe(id.reasons.other);
});
