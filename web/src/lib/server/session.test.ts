import { create, fromBinary, toBinary } from '@bufbuild/protobuf';
import { beforeEach, expect, test, vi } from 'vitest';
import { SessionSchema, UserSchema } from '$proto/accounts_pb.ts';
import { ErrorBodySchema } from '$proto/common_pb.ts';
import { forward, renew } from './session.ts';

type Call = { path: string; authorization: string | null; id: string | null };
let calls: Call[];
let answer: (call: Call) => Response | Promise<Response>;

const session = (name: string) =>
	new Response(toBinary(SessionSchema, create(SessionSchema, {
		accessToken: `access-${name}`,
		refreshToken: `refresh-${name}`,
		accessExpiresAtMs: BigInt(Date.now() + 900_000),
		user: { name: 'Ayu' },
	})));
const refusal = (status: number, key: string) =>
	new Response(toBinary(ErrorBodySchema, create(ErrorBodySchema, { key })), { status });
const fine = () => new Response(toBinary(UserSchema, create(UserSchema, { name: 'Ayu' })));

const server = (async (url: string, init: RequestInit) => {
	const headers = new Headers(init.headers);
	const call = { path: new URL(url).pathname.slice(5), authorization: headers.get('authorization'), id: headers.get('x-command-id') };
	calls.push(call);
	return answer(call);
}) as typeof fetch;

function browser(cookies: Record<string, string>) {
	const jar = new Map(Object.entries(cookies));
	return {
		jar,
		visit: {
			url: new URL('https://example.com/'),
			fetch: server,
			cookies: {
				get: (name: string) => jar.get(name),
				set: (name: string, value: string) => void jar.set(name, value),
				delete: (name: string) => void jar.delete(name),
			},
		},
	};
}

const post = (headers: Record<string, string> = {}) =>
	new Request('https://example.com/api', {
		method: 'POST',
		body: new Uint8Array([1]),
		headers: { 'content-type': 'application/x-protobuf', ...headers },
	});
const keyOf = async (response: Response) => fromBinary(ErrorBodySchema, new Uint8Array(await response.arrayBuffer())).key;

beforeEach(() => {
	calls = [];
	answer = fine;
});

test('the access token goes to the server and the command keeps its id', async () => {
	const { visit } = browser({ access: 'a', refresh: 'r' });
	const response = await forward(visit, post({ 'x-command-id': 'one' }), 'accounts', 'Me');
	expect(response.status).toBe(200);
	expect(calls).toEqual([{ path: 'accounts/Me', authorization: 'Bearer a', id: 'one' }]);
});

test('signing in keeps the tokens in cookies and out of the page', async () => {
	answer = () => session('new');
	const { visit, jar } = browser({});
	const response = await forward(visit, post(), 'accounts', 'SignInWithPassword');
	const seen = fromBinary(SessionSchema, new Uint8Array(await response.arrayBuffer()));
	expect(seen.user?.name).toBe('Ayu');
	expect([seen.accessToken, seen.refreshToken]).toEqual(['', '']);
	expect(Object.fromEntries(jar)).toEqual({ access: 'access-new', refresh: 'refresh-new' });
});

test('an access token that ran out is renewed first', async () => {
	answer = ({ path }) => (path === 'accounts/Refresh' ? session('new') : fine());
	const { visit, jar } = browser({ refresh: 'r' });
	await forward(visit, post(), 'accounts', 'Me');
	expect(calls.map((call) => [call.path, call.authorization])).toEqual([
		['accounts/Refresh', null],
		['accounts/Me', 'Bearer access-new'],
	]);
	expect(jar.get('refresh')).toBe('refresh-new');
});

test('requests at the same moment renew once', async () => {
	answer = async ({ path }) => {
		await new Promise((done) => setTimeout(done, 5));
		return path === 'accounts/Refresh' ? session('new') : fine();
	};
	const people = [1, 2, 3].map(() => browser({ refresh: 'same' }));
	await Promise.all(people.map(({ visit }) => forward(visit, post(), 'accounts', 'Me')));
	expect(calls.filter((call) => call.path === 'accounts/Refresh')).toHaveLength(1);
	expect(people.map(({ jar }) => jar.get('access'))).toEqual(['access-new', 'access-new', 'access-new']);
});

test('a request goes on by itself when the one renewing was cut off', async () => {
	vi.useFakeTimers();
	let first = true;
	answer = ({ path }) => {
		if (path !== 'accounts/Refresh') return fine();
		if (!first) return session('new');
		first = false;
		return new Promise(() => {});
	};
	void forward(browser({ refresh: 'cut' }).visit, post(), 'accounts', 'Me');
	const { visit, jar } = browser({ refresh: 'cut' });
	const second = forward(visit, post(), 'accounts', 'Me');
	await vi.advanceTimersByTimeAsync(4000);
	vi.useRealTimers();
	expect(await Promise.race([second.then(({ status }) => status), new Promise((done) => setTimeout(done, 100, 'waits'))])).toBe(200);
	expect(jar.get('access')).toBe('access-new');
});

test('an access token the server no longer takes is renewed once', async () => {
	answer = ({ path, authorization }) =>
		path === 'accounts/Refresh' ? session('new') : authorization === 'Bearer access-new' ? fine() : refusal(401, 'signed_out');
	const { visit } = browser({ access: 'old', refresh: 'r' });
	expect((await forward(visit, post(), 'accounts', 'Me')).status).toBe(200);
	expect(calls).toHaveLength(3);
});

test('a device that was signed out elsewhere loses its cookies', async () => {
	answer = () => refusal(401, 'signed_out');
	const { visit, jar } = browser({ access: 'a', refresh: 'r' });
	const response = await forward(visit, post(), 'accounts', 'Me');
	expect(await keyOf(response)).toBe('signed_out');
	expect(jar.size).toBe(0);
});

test('a server that is away signs nobody out', async () => {
	answer = () => Promise.reject(new TypeError('no connection'));
	const { visit, jar } = browser({ refresh: 'r' });
	const response = await forward(visit, post(), 'accounts', 'Me');
	expect(response.status).toBe(503);
	expect(await keyOf(response)).toBe('offline');
	expect(jar.get('refresh')).toBe('r');
});

test('signing out clears the cookies, but not while the server is away', async () => {
	const { visit, jar } = browser({ access: 'a', refresh: 'r' });
	answer = () => Promise.reject(new TypeError('no connection'));
	expect((await forward(visit, post(), 'accounts', 'SignOut')).status).toBe(503);
	expect(jar.size).toBe(2);
	answer = fine;
	await forward(visit, post(), 'accounts', 'SignOut');
	expect(jar.size).toBe(0);
});

test('other sites, forms and the browser itself get no way in', async () => {
	const { visit } = browser({ access: 'a', refresh: 'r' });
	const refused = [
		await forward(visit, post({ 'sec-fetch-site': 'cross-site' }), 'accounts', 'Me'),
		await forward(visit, post({ 'content-type': 'text/plain' }), 'accounts', 'Me'),
		await forward(visit, post(), 'accounts', 'Refresh'),
		await forward(visit, post(), '..', 'Me'),
	];
	expect(refused.map((response) => response.status)).toEqual([403, 403, 404, 404]);
	expect(calls).toEqual([]);
});

test('renewing for a page says whether someone is signed in', async () => {
	expect(await renew(browser({}).visit)).toBe(false);
	expect(await renew(browser({ access: 'a', refresh: 'r' }).visit)).toBe(true);
	answer = () => refusal(401, 'signed_out');
	expect(await renew(browser({ refresh: 'gone' }).visit)).toBe(false);
});
