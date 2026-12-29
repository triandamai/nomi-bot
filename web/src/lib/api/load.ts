import { error, redirect } from '@sveltejs/kit';
import { Refused } from './client.ts';

/** For what a page can't do without: asks to sign in again, or shows the error page. */
export async function needed<T>(work: Promise<T>): Promise<T> {
	try {
		return await work;
	} catch (refused) {
		if (!(refused instanceof Refused)) throw refused;
		if (refused.key === 'signed_out') redirect(303, '/sign-in');
		if (refused.key === 'not_found' || refused.key === 'forbidden') error(404, 'not_found');
		error(503, refused.key);
	}
}

/** For what can be missing: the page shows why, and the rest still works. */
export async function maybe<T>(work: Promise<T>): Promise<{ value: T; refused?: undefined } | { value?: undefined; refused: string }> {
	try {
		return { value: await work };
	} catch (refused) {
		if (!(refused instanceof Refused)) throw refused;
		if (refused.key === 'signed_out') redirect(303, '/sign-in');
		return { refused: refused.key };
	}
}
