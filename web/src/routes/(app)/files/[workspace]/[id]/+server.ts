import { STORAGE_URL } from '$app/env/private';
import { error, redirect } from '@sveltejs/kit';
import { reads } from '#lib/api/client.ts';
import { needed } from '#lib/api/load.ts';
import { Files } from '$proto/files_pb.ts';
import type { RequestHandler } from './$types';

/** A file, or its small picture. The server checks who asks, and gives an address in storage that works for a few minutes. */
export const GET: RequestHandler = async ({ fetch, locals, params, url }) => {
	if (!locals.signedIn) redirect(303, '/sign-in');
	const wanted = { workspaceId: params.workspace, ids: [params.id], previews: url.searchParams.has('preview') };
	const { items } = await needed(reads(Files, fetch).links(wanted));
	if (!items[0]) error(404, 'not_found');
	redirect(302, items[0].url, { external: [STORAGE_URL] });
};
