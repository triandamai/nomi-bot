import { create, fromBinary, toBinary, type DescMessage, type MessageInitShape, type MessageShape } from '@bufbuild/protobuf';
import {
	ConfirmOAuthRequestSchema,
	ListPublicProvidersRequestSchema,
	OAuthConfirmedSchema,
	OAuthPageSchema,
	OAuthSessionSchema,
	PublicMaintenanceSchema,
	PublicProviderListSchema,
	SignInWithOAuthRequestSchema,
	StartOAuthRequestSchema,
	StatusRequestSchema,
} from '$proto/admin_pb.ts';
import { ErrorBodySchema } from '$proto/common_pb.ts';
import { Refused } from '../api/client.ts';
import { APP_SCHEME } from '../app.ts';
import { browserName } from '../features/account/sign-in.svelte.ts';
import { googleIsOn } from './google.ts';
import { keep, options, send, type Visit } from './session.ts';

export interface SignInProviders {
	emailPassword: boolean;
	emailCode: boolean;
	google: boolean;
	github: boolean;
}

export interface PublicMaintenance {
	enabled: boolean;
	message: string;
}

interface Trip {
	state: string;
	verifier: string;
	challenge: string;
	app?: string;
	secret?: string;
}

const COOKIE = 'github';
const TEN_MINUTES = 10 * 60;
const PATIENCE = 1_500;

const base64url = (bytes: Uint8Array) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const random = () => base64url(crypto.getRandomValues(new Uint8Array(32)));
const challengeOf = async (verifier: string) => base64url(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier))));
const go = (location: string) => new Response(null, { status: 303, headers: { location, 'cache-control': 'no-store' } });

async function ask<Q extends DescMessage, A extends DescMessage>(
	visit: Pick<Visit, 'fetch'>,
	method: string,
	question: Q,
	request: MessageInitShape<Q>,
	answer: A,
	patience?: number,
): Promise<MessageShape<A>> {
	let response: Response;
	try {
		response = await send(visit, `admin/${method}`, toBinary(question, create(question, request)), undefined, undefined, patience);
	} catch {
		throw new Refused('offline');
	}
	const bytes = new Uint8Array(await response.arrayBuffer());
	if (!response.ok) throw new Refused(fromBinary(ErrorBodySchema, bytes).key);
	return fromBinary(answer, bytes);
}

/** Converts active provider records into booleans for the sign-in screen. */
export function summarizeProviders(providers: readonly { id: string }[]): SignInProviders {
	const ids = new Set(providers.map((p) => p.id));
	return {
		emailPassword: ids.has('email_password'),
		emailCode: ids.has('email_code'),
		google: ids.has('google'),
		github: ids.has('github'),
	};
}

/** Fetches active sign-in providers via /api/admin/ListPublicProviders, falling back safely if unavailable. */
export async function fetchProviders(visit: Pick<Visit, 'fetch'>): Promise<SignInProviders> {
	try {
		const { providers } = await ask(visit, 'ListPublicProviders', ListPublicProvidersRequestSchema, {}, PublicProviderListSchema, PATIENCE);
		return summarizeProviders(providers);
	} catch {
		// Fall through to legacy discovery.
	}
	return {
		emailPassword: true,
		emailCode: true,
		google: await googleIsOn(visit),
		github: false,
	};
}

/** Fetches public maintenance status via /api/admin/Status without failing the page when unreachable. */
export async function fetchMaintenance(visit: Pick<Visit, 'fetch'>): Promise<PublicMaintenance> {
	try {
		const status = await ask(visit, 'Status', StatusRequestSchema, {}, PublicMaintenanceSchema, PATIENCE);
		return { enabled: status.enabled, message: status.message };
	} catch {
		return { enabled: false, message: '' };
	}
}

function appAddress(to: string): string | undefined {
	if (to === 'app') return `${APP_SCHEME}://github`;
	const port = /^\d{4,5}$/.test(to) ? Number(to) : 0;
	return port >= 1024 && port <= 65_535 ? `http://127.0.0.1:${port}/` : undefined;
}

function backTo(app: string | undefined, name: 'code' | 'problem', value: string) {
	return app ? go(`${app}?${new URLSearchParams({ [name]: value })}`) : go(`/sign-in?${new URLSearchParams({ [name]: value })}`);
}

const keyOf = (error: unknown) => (error instanceof Refused ? error.key : 'other');

/** Sends someone to GitHub to sign in via /api/admin/StartOAuth. */
export async function startGithub(visit: Visit, search: URLSearchParams): Promise<Response> {
	const to = search.get('to');
	const app = to === null ? undefined : appAddress(to);
	const challenge = search.get('challenge');
	if (to !== null && (!app || !challenge)) return go('/sign-in?problem=github_failed');

	const trip: Trip = app
		? { state: random(), verifier: random(), challenge: challenge!, app }
		: { state: random(), verifier: random(), challenge: '', secret: random() };
	if (trip.secret) trip.challenge = await challengeOf(trip.secret);
	try {
		const { url } = await ask(visit, 'StartOAuth', StartOAuthRequestSchema, {
			provider: 'github',
			state: trip.state,
			codeChallenge: await challengeOf(trip.verifier),
		}, OAuthPageSchema);
		visit.cookies.set(COOKIE, JSON.stringify(trip), { ...options(visit, TEN_MINUTES), path: '/github' });
		return go(url);
	} catch (error) {
		return backTo(app, 'problem', keyOf(error));
	}
}

function readTrip(cookie: string | undefined): Trip | undefined {
	try {
		return cookie ? (JSON.parse(cookie) as Trip) : undefined;
	} catch {
		return undefined;
	}
}

/** Handles GitHub's callback redirect and establishes an httpOnly session cookie via Protobuf RPC. */
export async function finishGithub(visit: Visit, search: URLSearchParams, agent: string): Promise<Response> {
	const trip = readTrip(visit.cookies.get(COOKIE));
	visit.cookies.delete(COOKIE, { path: '/github' });
	if (!trip || trip.state !== search.get('state')) return go('/sign-in?problem=github_failed');
	const oauthCode = search.get('code');
	if (!oauthCode) return trip.app ? backTo(trip.app, 'problem', 'cancelled') : go('/sign-in');

	try {
		const { code } = await ask(visit, 'ConfirmOAuth', ConfirmOAuthRequestSchema, {
			provider: 'github',
			code: oauthCode,
			verifier: trip.verifier,
			challenge: trip.challenge,
		}, OAuthConfirmedSchema);
		if (trip.app) return backTo(trip.app, 'code', code);
		const session = await ask(visit, 'SignInWithOAuth', SignInWithOAuthRequestSchema, {
			provider: 'github',
			code,
			verifier: trip.secret ?? '',
			deviceName: browserName(agent),
			platform: 'web',
		}, OAuthSessionSchema);
		keep(visit, session);
		return go('/notes');
	} catch (error) {
		return backTo(trip.app, 'problem', keyOf(error));
	}
}
