import { create, fromBinary, toBinary, type DescMessage, type MessageInitShape, type MessageShape } from '@bufbuild/protobuf';
import {
	ConfirmGoogleRequestSchema,
	GoogleConfirmedSchema,
	GooglePageSchema,
	OptionsRequestSchema,
	SessionSchema,
	SignInOptionsSchema,
	SignInWithGoogleRequestSchema,
	StartGoogleRequestSchema,
} from '$proto/accounts_pb.ts';
import { ErrorBodySchema } from '$proto/common_pb.ts';
import { Refused } from '../api/client.ts';
import { APP_SCHEME } from '../app.ts';
import { browserName } from '../features/account/sign-in.svelte.ts';
import { keep, options, send, type Visit } from './session.ts';

// Signing in with Google, for this browser and for the apps. An app opens /google with a challenge
// and gets a code back, which only works with the secret it kept.

/** What the visit to Google was for, in a cookie until the person comes back. */
interface Trip {
	state: string;
	/** Proves to Google that this browser started it. */
	verifier: string;
	/** Of the app, or of this browser itself. */
	challenge: string;
	/** Where the app hears about it. Missing for this browser, which has a secret instead. */
	app?: string;
	secret?: string;
}

const COOKIE = 'google';
const TEN_MINUTES = 10 * 60;
/** The sign-in page doesn't wait long to know about one button. */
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
		response = await send(visit, `accounts/${method}`, toBinary(question, create(question, request)), undefined, undefined, patience);
	} catch {
		throw new Refused('offline');
	}
	const bytes = new Uint8Array(await response.arrayBuffer());
	if (!response.ok) throw new Refused(fromBinary(ErrorBodySchema, bytes).key);
	return fromBinary(answer, bytes);
}

export async function googleIsOn(visit: Pick<Visit, 'fetch'>): Promise<boolean> {
	try {
		return (await ask(visit, 'Options', OptionsRequestSchema, {}, SignInOptionsSchema, PATIENCE)).googlePage !== '';
	} catch {
		return false;
	}
}

/** Phones open their app by its own kind of address. A computer's app listens on a port of its own. */
function appAddress(to: string): string | undefined {
	if (to === 'app') return `${APP_SCHEME}://google`;
	const port = /^\d{4,5}$/.test(to) ? Number(to) : 0;
	return port >= 1024 && port <= 65_535 ? `http://127.0.0.1:${port}/` : undefined;
}

function backTo(app: string | undefined, name: 'code' | 'problem', value: string) {
	return app ? go(`${app}?${new URLSearchParams({ [name]: value })}`) : go(`/sign-in?${new URLSearchParams({ [name]: value })}`);
}

const keyOf = (error: unknown) => (error instanceof Refused ? error.key : 'other');

/** Sends someone to Google. */
export async function start(visit: Visit, search: URLSearchParams): Promise<Response> {
	const to = search.get('to');
	const app = to === null ? undefined : appAddress(to);
	const challenge = search.get('challenge');
	// Not from one of our apps, so there is nowhere to go back to.
	if (to !== null && (!app || !challenge)) return go('/sign-in?problem=google_failed');

	const trip: Trip = app ? { state: random(), verifier: random(), challenge: challenge!, app } : { state: random(), verifier: random(), challenge: '', secret: random() };
	if (trip.secret) trip.challenge = await challengeOf(trip.secret);
	try {
		const request = { state: trip.state, codeChallenge: await challengeOf(trip.verifier) };
		const { url } = await ask(visit, 'StartGoogle', StartGoogleRequestSchema, request, GooglePageSchema);
		visit.cookies.set(COOKIE, JSON.stringify(trip), { ...options(visit, TEN_MINUTES), path: '/google' });
		return go(url);
	} catch (error) {
		return backTo(app, 'problem', keyOf(error));
	}
}

function read(cookie: string | undefined): Trip | undefined {
	try {
		return cookie ? JSON.parse(cookie) : undefined;
	} catch {
		return undefined;
	}
}

/** Where Google sends them back to. */
export async function finish(visit: Visit, search: URLSearchParams, agent: string): Promise<Response> {
	const trip = read(visit.cookies.get(COOKIE));
	visit.cookies.delete(COOKIE, { path: '/google' });
	// Started in another browser, by someone else, or too long ago.
	if (!trip || trip.state !== search.get('state')) return go('/sign-in?problem=google_failed');
	const googleCode = search.get('code');
	// They changed their mind.
	if (!googleCode) return trip.app ? backTo(trip.app, 'problem', 'cancelled') : go('/sign-in');

	try {
		const request = { googleCode, googleVerifier: trip.verifier, challenge: trip.challenge };
		const { code } = await ask(visit, 'ConfirmGoogle', ConfirmGoogleRequestSchema, request, GoogleConfirmedSchema);
		if (trip.app) return backTo(trip.app, 'code', code);
		const device = { name: browserName(agent), platform: 'web' };
		const session = await ask(visit, 'SignInWithGoogle', SignInWithGoogleRequestSchema, { code, verifier: trip.secret, device }, SessionSchema);
		keep(visit, session);
		return go('/notes');
	} catch (error) {
		return backTo(trip.app, 'problem', keyOf(error));
	}
}
