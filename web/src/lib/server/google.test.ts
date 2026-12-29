import { create, toBinary, type DescMessage, type MessageInitShape } from '@bufbuild/protobuf';
import { beforeEach, expect, test } from 'vitest';
import { GoogleConfirmedSchema, GooglePageSchema, SessionSchema, SignInOptionsSchema } from '$proto/accounts_pb.ts';
import { ErrorBodySchema } from '$proto/common_pb.ts';
import { APP_SCHEME } from '../app.ts';
import { finish, googleIsOn, start } from './google.ts';

const reply = <S extends DescMessage>(schema: S, value: MessageInitShape<S>, status = 200) => new Response(toBinary(schema, create(schema, value)) as BodyInit, { status });
const refusal = (key: string) => reply(ErrorBodySchema, { key }, 409);

let asked: string[];
let answers: Record<string, () => Response>;

beforeEach(() => {
	asked = [];
	answers = {
		StartGoogle: () => reply(GooglePageSchema, { url: 'https://google.example/auth' }),
		ConfirmGoogle: () => reply(GoogleConfirmedSchema, { code: 'ours' }),
		SignInWithGoogle: () => reply(SessionSchema, { accessToken: 'a', refreshToken: 'r', accessExpiresAtMs: BigInt(Date.now() + 900_000) }),
	};
});

function browser() {
	const jar = new Map<string, string>();
	const visit = {
		url: new URL('https://example.com/google'),
		fetch: (async (url: string) => {
			const method = url.split('/').at(-1)!;
			asked.push(method);
			return answers[method]!();
		}) as typeof fetch,
		cookies: {
			get: (name: string) => jar.get(name),
			set: (name: string, value: string) => void jar.set(name, value),
			delete: (name: string) => void jar.delete(name),
		},
	};
	return { jar, visit };
}

const to = (response: Response) => response.headers.get('location');
const begin = async (query = '') => {
	const { jar, visit } = browser();
	const response = await start(visit, new URLSearchParams(query));
	return { jar, visit, response, state: jar.has('google') ? (JSON.parse(jar.get('google')!).state as string) : '' };
};
const back = (state: string, more = 'code=theirs') => new URLSearchParams(`state=${state}&${more}`);

test('this browser is signed in, and the cookie of the trip is gone', async () => {
	const { jar, visit, response, state } = await begin();
	expect(to(response)).toBe('https://google.example/auth');
	expect(to(await finish(visit, back(state), 'Firefox'))).toBe('/notes');
	expect(asked).toEqual(['StartGoogle', 'ConfirmGoogle', 'SignInWithGoogle']);
	expect(Object.fromEntries(jar)).toEqual({ access: 'a', refresh: 'r' });
});

test('an app gets the code at its own address, and this browser stays signed out', async () => {
	for (const [query, address] of [['to=app', `${APP_SCHEME}://google?code=ours`], ['to=50123', 'http://127.0.0.1:50123/?code=ours']] as const) {
		const { jar, visit, state } = await begin(`${query}&challenge=abc`);
		expect(to(await finish(visit, back(state), ''))).toBe(address);
		expect(jar.size).toBe(0);
	}
	expect(asked).not.toContain('SignInWithGoogle');
});

test('a code is sent to our own apps only', async () => {
	for (const query of ['to=https://evil.example&challenge=abc', 'to=80&challenge=abc', 'to=1.2.3.4&challenge=abc', 'to=app']) {
		const { jar, response } = await begin(query);
		expect(to(response), query).toBe('/sign-in?problem=google_failed');
		expect(jar.size).toBe(0);
	}
	expect(asked).toEqual([]);
});

test('coming back to something this browser did not start does nothing', async () => {
	const { visit, state } = await begin();
	expect(to(await finish(visit, back('another'), ''))).toBe('/sign-in?problem=google_failed');
	// The first answer used the trip up.
	expect(to(await finish(visit, back(state), ''))).toBe('/sign-in?problem=google_failed');
	expect(to(await finish(browser().visit, back('undefined'), ''))).toBe('/sign-in?problem=google_failed');
	expect(asked).toEqual(['StartGoogle']);
});

test('changing your mind is not a problem', async () => {
	const web = await begin();
	expect(to(await finish(web.visit, back(web.state, 'error=access_denied'), ''))).toBe('/sign-in');
	const app = await begin('to=app&challenge=abc');
	expect(to(await finish(app.visit, back(app.state, 'error=access_denied'), ''))).toBe(`${APP_SCHEME}://google?problem=cancelled`);
});

test('a refusal is told where it was started', async () => {
	answers.ConfirmGoogle = () => refusal('google_unsure');
	const web = await begin();
	expect(to(await finish(web.visit, back(web.state), ''))).toBe('/sign-in?problem=google_unsure');
	const app = await begin('to=app&challenge=abc');
	expect(to(await finish(app.visit, back(app.state), ''))).toBe(`${APP_SCHEME}://google?problem=google_unsure`);
});

test('the button shows only when the server says so', async () => {
	const { visit } = browser();
	answers.Options = () => reply(SignInOptionsSchema, { googlePage: 'https://example.com/google' });
	expect(await googleIsOn(visit)).toBe(true);
	answers.Options = () => reply(SignInOptionsSchema, {});
	expect(await googleIsOn(visit)).toBe(false);
	answers.Options = () => {
		throw new TypeError('no connection');
	};
	expect(await googleIsOn(visit)).toBe(false);
});
