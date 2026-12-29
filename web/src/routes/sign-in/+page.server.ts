import { redirect } from '@sveltejs/kit';
import { fetchMaintenance, fetchProviders } from '#lib/server/auth.ts';
import { renew } from '#lib/server/session.ts';
import type { PageServerLoad } from './$types';

export const load: PageServerLoad = async (event) => {
	// Asked for real: cookies of a session that ended would send someone in circles.
	if (event.locals.signedIn && (await renew(event))) redirect(303, '/home');
	const { searchParams } = event.url;
	const [providers, maintenance] = await Promise.all([fetchProviders(event), fetchMaintenance(event)]);
	return {
		create: searchParams.has('create'),
		google: providers.google ? ('on' as const) : ('off' as const),
		github: providers.github ? ('on' as const) : ('off' as const),
		emailPassword: providers.emailPassword,
		emailCode: providers.emailCode,
		maintenance,
		problem: searchParams.get('problem') ?? undefined,
	};
};
