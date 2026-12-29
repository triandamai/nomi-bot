import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { Refused, type Client } from '#lib/api/client.ts';
import type { Accounts } from '$proto/accounts_pb.ts';
import { browserName, SignIn, type Step } from './sign-in.svelte.ts';

type Calls = [string, Record<string, unknown>][];
function accounts(refusals: Record<string, string> = {}) {
	const calls: Calls = [];
	const service = new Proxy({}, {
		get: (_, name: string) => async (request: Record<string, unknown>) => {
			calls.push([name, request]);
			if (refusals[name]) throw new Refused(refusals[name]);
			return { nextCodeInSeconds: 2 };
		},
	});
	return { calls, service: service as Client<typeof Accounts> };
}
function form(refusals?: Record<string, string>, start?: Step) {
	const { calls, service } = accounts(refusals);
	const done = vi.fn();
	const signIn = new SignIn(service, () => 'id', { name: 'Chrome', platform: 'web' }, done, start);
	signIn.email = 'ayu@example.com';
	return { signIn, calls, done, names: () => calls.map(([name]) => name) };
}

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

test('a code is asked for in the language of the page, and again only after a wait', async () => {
	const { signIn, calls } = form();
	signIn.password = 'half typed';
	await signIn.sendCode('sign-in-code', 'code');
	expect(calls).toEqual([['sendCode', { email: 'ayu@example.com', language: 'id' }]]);
	expect([signIn.step, signIn.password, signIn.wait]).toEqual(['sign-in-code', '', 2]);
	vi.advanceTimersByTime(5000);
	expect(signIn.wait).toBe(0);
});

test('a code without an account asks only for the name', async () => {
	const { signIn, done } = form({ signInWithCode: 'no_account' }, 'sign-in-code');
	signIn.code = '123456';
	await signIn.go();
	expect([signIn.step, signIn.code, signIn.refused, done.mock.calls.length]).toEqual(['create-code', '123456', null, 0]);
});

test('creating an account that exists signs in, since the code proves the address', async () => {
	const { signIn, names, done } = form({ signUp: 'account_exists' }, 'create-code');
	await signIn.go();
	expect([names(), done.mock.calls.length]).toEqual([['signUp', 'signInWithCode'], 1]);
});

test('a refusal stays on the step and moves nobody on', async () => {
	const { signIn, done } = form({ signInWithPassword: 'wrong_credentials' });
	await signIn.go();
	expect([signIn.step, signIn.refused?.key, signIn.busy, done.mock.calls.length]).toEqual(['sign-in', 'wrong_credentials', null, 0]);
});

test('a browser has a name people recognise', () => {
	const mac = 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36';
	expect(browserName(mac)).toBe('Chrome, macOS');
	expect(browserName('Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) Version/19.0 Mobile Safari/604.1')).toBe('Safari, iOS');
	expect(browserName('curl')).toBe('Web');
});
