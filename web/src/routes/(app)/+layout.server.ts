import { STORAGE_URL } from '$app/env/private';
import { redirect } from '@sveltejs/kit';
import { fetchAdminMe } from '#lib/server/session.ts';
import type { LayoutServerLoad } from './$types';

export const load: LayoutServerLoad = async (event) => {
	if (!event.locals.signedIn) redirect(303, '/sign-in');
	const adminMe = await fetchAdminMe(event);
	return {
		chosenWorkspace: event.cookies.get('workspace'),
		takesFiles: STORAGE_URL !== '',
		isAdmin: adminMe !== null,
	};
};
