import { createHash } from 'node:crypto';
import { expect, test } from 'vitest';
import { base64, md5 } from './md5.ts';

test('gives the same as everyone else, at every length around a block', () => {
	const bytes = Uint8Array.from({ length: 200 }, (_, at) => (at * 37) % 256);
	for (let length = 0; length <= 200; length++) {
		const part = bytes.subarray(0, length);
		const right = createHash('md5').update(part).digest();
		expect(base64(md5(part))).toBe(right.toString('base64'));
	}
});

test('is fast enough for a part', () => {
	const part = new Uint8Array(8 * 1024 * 1024).fill(7);
	const start = performance.now();
	expect(base64(md5(part))).toBe(createHash('md5').update(part).digest('base64'));
	expect(performance.now() - start).toBeLessThan(1000);
});
