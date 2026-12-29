import { redirect } from '@sveltejs/kit';
import { fetchAdminMe } from '#lib/server/session.ts';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	if (!event.locals.signedIn) redirect(303, '/sign-in');
	const me = await fetchAdminMe(event);
	if (!me) redirect(303, '/home');
	return { me };
};
