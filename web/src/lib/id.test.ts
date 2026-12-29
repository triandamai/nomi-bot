import { expect, test } from 'vitest';
import { newId } from './id.ts';

test('ids are UUIDs of version 7 that sort by time', () => {
	const at = Date.UTC(2026, 11, 27);
	const id = newId(at);
	expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
	expect(parseInt(id.replaceAll('-', '').slice(0, 12), 16)).toBe(at);
	expect(newId(at + 1) > id).toBe(true);
});
