import { create, fromBinary, toBinary } from '@bufbuild/protobuf';
import { SERVER_URL } from '$app/env/private';
import type { Cookies } from '@sveltejs/kit';
import { RefreshRequestSchema, SessionSchema } from '$proto/accounts_pb.ts';
import { AdminMeRequestSchema, AdminMeSchema } from '$proto/admin_pb.ts';
import { ErrorBodySchema } from '$proto/common_pb.ts';
import { PROTOBUF } from '../api/client.ts';

// The tokens stay in cookies that scripts can't read. The browser calls the website, and the
// website calls the server with the token.

/** The parts of a SvelteKit event used here. */
export interface Visit {
	url: Pick<URL, 'hostname'>;
	fetch: typeof fetch;
	cookies: {
		get: (name: string) => string | undefined;
		set: (name: string, value: string, options: Parameters<Cookies['set']>[2]) => void;
		delete: (name: string, options: Parameters<Cookies['delete']>[1]) => void;
	};
}

const LARGEST = 2 * 1024 * 1024;
/** How long to wait for another request that is renewing. It may have been cut off, and then never answers. */
const OTHER_RENEWS_MS = 3_000;
const SIXTY_DAYS = 60 * 24 * 60 * 60;
/** Answered with a new session. */
const SIGNS_IN = new Set(['SignUp', 'SignInWithCode', 'SignInWithPassword', 'SignInWithGoogle', 'ResetPassword']);

const refuse = (status: number, key: string) =>
	new Response(toBinary(ErrorBodySchema, create(ErrorBodySchema, { key })) as BodyInit, { status, headers: { 'content-type': PROTOBUF } });

export function options(visit: Visit, maxAge: number) {
	// Safari doesn't keep a secure cookie from http://localhost.
	return { path: '/', httpOnly: true, secure: visit.url.hostname !== 'localhost', sameSite: 'lax', maxAge } as const;
}

export function keep(visit: Visit, session: { accessToken: string; refreshToken: string; accessExpiresAtMs: bigint }) {
	// Gone from the browser a little before the server stops taking it.
	const left = Math.floor((Number(session.accessExpiresAtMs) - Date.now()) / 1000) - 30;
	visit.cookies.set('access', session.accessToken, options(visit, Math.max(left, 1)));
	visit.cookies.set('refresh', session.refreshToken, options(visit, SIXTY_DAYS));
}

function forget(visit: Visit) {
	visit.cookies.delete('access', { path: '/' });
	visit.cookies.delete('refresh', { path: '/' });
}

export function send(
	visit: Pick<Visit, 'fetch'>,
	path: string,
	body: Uint8Array,
	token?: string,
	id?: string | null,
	patience = 10_000,
): Promise<Response> {
	const headers: Record<string, string> = { 'content-type': PROTOBUF };
	if (token) headers.authorization = `Bearer ${token}`;
	if (id) headers['x-command-id'] = id;
	return visit.fetch(`${SERVER_URL}/api/${path}`, {
		method: 'POST',
		headers,
		body: body as BodyInit,
		signal: AbortSignal.timeout(patience),
	});
}

type Renewed = { session: ReturnType<typeof read> } | 'signed out' | 'offline';
const read = (bytes: ArrayBuffer) => fromBinary(SessionSchema, new Uint8Array(bytes));

/** One at a time for each token: a page often asks for several things at once. */
const renewing = new Map<string, Promise<Renewed>>();

async function swap(visit: Visit, refreshToken: string): Promise<Renewed> {
	try {
		const body = toBinary(RefreshRequestSchema, create(RefreshRequestSchema, { refreshToken }));
		const response = await send(visit, 'accounts/Refresh', body);
		if (response.ok) return { session: read(await response.arrayBuffer()) };
		return response.status === 401 ? 'signed out' : 'offline';
	} catch {
		return 'offline';
	}
}

/** The access token, a new one if needed. */
async function token(visit: Visit, fresh = false): Promise<{ token: string } | 'signed out' | 'offline'> {
	const access = visit.cookies.get('access');
	if (access && !fresh) return { token: access };
	const refresh = visit.cookies.get('refresh');
	if (!refresh) return 'signed out';
	const other = renewing.get(refresh);
	let renewed = other && (await Promise.race([other, new Promise<undefined>((done) => setTimeout(done, OTHER_RENEWS_MS))]));
	if (!renewed) {
		const work = swap(visit, refresh);
		renewing.set(refresh, work);
		renewed = await work;
		if (renewing.get(refresh) === work) renewing.delete(refresh);
	}
	if (renewed === 'signed out') forget(visit);
	if (typeof renewed === 'string') return renewed;
	keep(visit, renewed.session);
	return { token: renewed.session.accessToken };
}

/** Before a page is made: renews the session if needed, and says whether there is one. */
export async function renew(visit: Visit): Promise<boolean> {
	return (await token(visit)) !== 'signed out';
}

/** Passes a request of the browser on to the server. */
export async function forward(visit: Visit, request: Request, feature: string, method: string): Promise<Response> {
	// Another site can't send this type without asking first, and it is never allowed.
	const site = request.headers.get('sec-fetch-site');
	if ((site && site !== 'same-origin') || request.headers.get('content-type') !== PROTOBUF) return refuse(403, 'forbidden');
	const path = `${feature}/${method}`;
	if (!/^[a-z][a-z0-9_]*\/[A-Za-z][A-Za-z0-9]*$/.test(path) || path === 'accounts/Refresh') return refuse(404, 'not_found');
	if (Number(request.headers.get('content-length')) > LARGEST) return refuse(413, 'too_large');
	const body = new Uint8Array(await request.arrayBuffer());
	const id = request.headers.get('x-command-id');

	try {
		const open = feature === 'accounts' && (SIGNS_IN.has(method) || method === 'SendCode');
		let access = open ? undefined : await token(visit);
		if (access === 'offline') return refuse(503, 'offline');
		if (access === 'signed out') return refuse(401, 'signed_out');
		let response = await send(visit, path, body, access?.token, id);
		if (response.status === 401 && access) {
			// Refused although it hadn't run out. A new one settles it.
			access = await token(visit, true);
			if (access === 'offline') return refuse(503, 'offline');
			if (access === 'signed out') {
				forget(visit);
				return refuse(401, 'signed_out');
			}
			response = await send(visit, path, body, access.token, id);
		}

		let bytes: Uint8Array = new Uint8Array(await response.arrayBuffer());
		if (response.ok && path === 'accounts/SignOut') forget(visit);
		if (response.ok && feature === 'accounts' && SIGNS_IN.has(method)) {
			const session = fromBinary(SessionSchema, bytes);
			keep(visit, session);
			bytes = toBinary(SessionSchema, { ...session, accessToken: '', refreshToken: '' });
		}
		return new Response(bytes as BodyInit, { status: response.status, headers: { 'content-type': PROTOBUF, 'cache-control': 'no-store' } });
	} catch {
		return refuse(503, 'offline');
	}
}

/** Returns the signed-in user's admin profile via /api/admin/Me if they are admin staff, otherwise null. */
export async function fetchAdminMe(
	visit: Visit,
	patience = 2_000,
): Promise<{ userId: string; role: string; permissions: string[] } | null> {
	try {
		let access = await token(visit);
		if (typeof access === 'string') return null;
		const body = toBinary(AdminMeRequestSchema, create(AdminMeRequestSchema, {}));
		let response = await send(visit, 'admin/Me', body, access.token, null, patience);
		if (response.status === 401) {
			access = await token(visit, true);
			if (typeof access === 'string') return null;
			response = await send(visit, 'admin/Me', body, access.token, null, patience);
		}
		if (!response.ok) return null;
		const me = fromBinary(AdminMeSchema, new Uint8Array(await response.arrayBuffer()));
		return { userId: me.userId, role: me.role, permissions: [...me.permissions] };
	} catch {
		return null;
	}
}
