import { create, toBinary, type DescMessage, type MessageInitShape } from '@bufbuild/protobuf';
import { expect, test } from 'vitest';
import {
	OAuthConfirmedSchema,
	OAuthPageSchema,
	OAuthSessionSchema,
	PublicMaintenanceSchema,
	PublicProviderListSchema,
} from '$proto/admin_pb.ts';
import { ErrorBodySchema } from '$proto/common_pb.ts';
import { fetchMaintenance, fetchProviders, finishGithub, startGithub, summarizeProviders } from './auth.ts';

const reply = <S extends DescMessage>(schema: S, value: MessageInitShape<S>, status = 200) =>
	new Response(toBinary(schema, create(schema, value)) as BodyInit, { status });

function browser(handler: (method: string) => Response) {
	const jar = new Map<string, string>();
	const visit = {
		url: new URL('https://example.com/github'),
		fetch: ((url: string) => Promise.resolve(handler(url.split('/').at(-1)!))) as typeof fetch,
		cookies: {
			get: (name: string) => jar.get(name),
			set: (name: string, value: string) => void jar.set(name, value),
			delete: (name: string) => void jar.delete(name),
		},
	};
	return { jar, visit };
}

test('summarizeProviders maps active provider ids to sign-in flags', () => {
	expect(summarizeProviders([{ id: 'email_password' }, { id: 'github' }])).toEqual({
		emailPassword: true,
		emailCode: false,
		google: false,
		github: true,
	});
	expect(summarizeProviders([])).toEqual({
		emailPassword: false,
		emailCode: false,
		google: false,
		github: false,
	});
});

test('fetchProviders reads /api/admin/ListPublicProviders and falls back safely when offline', async () => {
	const online = browser((method) => {
		if (method === 'ListPublicProviders') {
			return reply(PublicProviderListSchema, {
				providers: [
					{ id: 'email_code', displayName: 'Email code', kind: 'credentials', page: '' },
					{ id: 'google', displayName: 'Google', kind: 'oauth', page: '/google' },
					{ id: 'github', displayName: 'GitHub', kind: 'oauth', page: '/github' },
				],
			});
		}
		return new Response(null, { status: 404 });
	});
	expect(await fetchProviders(online.visit)).toEqual({
		emailPassword: false,
		emailCode: true,
		google: true,
		github: true,
	});

	const offline = browser(() => {
		throw new TypeError('offline');
	});
	expect(await fetchProviders(offline.visit)).toEqual({
		emailPassword: true,
		emailCode: true,
		google: false,
		github: false,
	});
});

test('fetchMaintenance reads /api/admin/Status and defaults to off when unreachable', async () => {
	const active = browser(() => reply(PublicMaintenanceSchema, { enabled: true, message: 'Upgrading database' }));
	expect(await fetchMaintenance(active.visit)).toEqual({ enabled: true, message: 'Upgrading database' });

	const offline = browser(() => {
		throw new TypeError('offline');
	});
	expect(await fetchMaintenance(offline.visit)).toEqual({ enabled: false, message: '' });
});

test('GitHub OAuth Protobuf RPC flow sets session cookies and clears the trip cookie', async () => {
	const called: string[] = [];
	const { jar, visit } = browser((method) => {
		called.push(method);
		if (method === 'StartOAuth') return reply(OAuthPageSchema, { url: 'https://github.example/authorize' });
		if (method === 'ConfirmOAuth') return reply(OAuthConfirmedSchema, { code: 'exchange-code' });
		if (method === 'SignInWithOAuth') {
			return reply(OAuthSessionSchema, {
				accessToken: 'acc-1',
				refreshToken: 'ref-1',
				deviceId: 'dev-1',
				accessExpiresAtMs: BigInt(Date.now() + 900_000),
			});
		}
		return new Response(null, { status: 404 });
	});

	const started = await startGithub(visit, new URLSearchParams());
	expect(started.headers.get('location')).toBe('https://github.example/authorize');
	const state = (JSON.parse(jar.get('github')!) as { state: string }).state;

	const finished = await finishGithub(visit, new URLSearchParams(`state=${state}&code=gh-code`), 'Chrome');
	expect(finished.headers.get('location')).toBe('/notes');
	expect(called).toEqual(['StartOAuth', 'ConfirmOAuth', 'SignInWithOAuth']);
	expect(Object.fromEntries(jar)).toEqual({ access: 'acc-1', refresh: 'ref-1' });
});

test('GitHub OAuth rejects mismatched state and propagates Protobuf ErrorBody keys', async () => {
	const { jar, visit } = browser((method) => {
		if (method === 'StartOAuth') return reply(OAuthPageSchema, { url: 'https://github.example/authorize' });
		if (method === 'ConfirmOAuth') return reply(ErrorBodySchema, { key: 'provider_disabled' }, 403);
		return new Response(null, { status: 404 });
	});

	await startGithub(visit, new URLSearchParams());
	const bad = await finishGithub(visit, new URLSearchParams('state=wrong&code=gh-code'), 'Chrome');
	expect(bad.headers.get('location')).toBe('/sign-in?problem=github_failed');

	await startGithub(visit, new URLSearchParams());
	const state = (JSON.parse(jar.get('github')!) as { state: string }).state;
	const disabled = await finishGithub(visit, new URLSearchParams(`state=${state}&code=gh-code`), 'Chrome');
	expect(disabled.headers.get('location')).toBe('/sign-in?problem=provider_disabled');
});
