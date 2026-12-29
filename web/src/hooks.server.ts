import type { Handle, HandleServerError } from '@sveltejs/kit/hooks';
import { STORAGE_URL } from '$app/env/private';
import { pickLanguage } from '#lib/i18n/index.ts';
import { pickTheme } from '#lib/look.ts';
import { allowStorage } from '#lib/server/policy.ts';
import { renew } from '#lib/server/session.ts';

export const handle: Handle = async ({ event, resolve }) => {
	const { cookies, locals, request, route, isSubRequest } = event;
	locals.language = pickLanguage(cookies.get('language'), request.headers.get('accept-language'));
	locals.theme = pickTheme(cookies.get('theme'));
	// Once here, so that everything a page asks for has a token that works.
	const inside = route.id?.startsWith('/(app)') && !isSubRequest;
	locals.signedIn = inside ? await renew(event) : cookies.get('refresh') !== undefined;

	const response = await resolve(event, {
		transformPageChunk: ({ html }) => html.replace('%language%', locals.language).replace('%theme%', locals.theme),
	});
	// On every page, since the browser keeps the policy of the first one it opened.
	const policy = response.headers.get('content-security-policy');
	if (policy) response.headers.set('content-security-policy', allowStorage(policy, STORAGE_URL));
	response.headers.set('x-content-type-options', 'nosniff');
	response.headers.set('referrer-policy', 'strict-origin-when-cross-origin');
	response.headers.set('permissions-policy', 'camera=(), microphone=(), geolocation=()');
	if (event.url.protocol === 'https:') response.headers.set('strict-transport-security', 'max-age=31536000');
	if (inside) response.headers.set('cache-control', 'private, no-store');
	return response;
};

export const handleError: HandleServerError = ({ kind, error, event }) => {
	// Ours, with a key the error page has words for.
	if (kind === 'app') return;
	if (kind === 'unknown') {
		// Never the address with its search, which may hold what someone wrote.
		console.error('page failed', event.route.id, error instanceof Error ? error.stack : 'without a reason');
		return { message: 'other' };
	}
	return { message: error.status === 404 ? 'not_found' : 'other' };
};
