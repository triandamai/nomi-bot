import { expect, test } from 'vitest';
import { allowStorage } from './policy.ts';

test('pages may send files to storage and show pictures from it, and nothing else', () => {
	const policy = "default-src 'self'; connect-src 'self' ws:; img-src 'self' data:; form-action 'self'";
	expect(allowStorage(policy, 'https://files.example.com')).toBe(
		"default-src 'self'; connect-src https://files.example.com 'self' ws:; img-src https://files.example.com 'self' data:; form-action 'self'",
	);
	expect(allowStorage(policy, '')).toBe(policy);
});
