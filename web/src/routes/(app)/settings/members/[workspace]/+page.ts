import { reads } from '#lib/api/client.ts';
import { needed } from '#lib/api/load.ts';
import { Accounts } from '$proto/accounts_pb.ts';
import { Workspaces } from '$proto/workspaces_pb.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, depends }) => {
	depends('live:account', 'app:members');
	const [members, me] = await needed(
		Promise.all([reads(Workspaces, fetch).members({ workspaceId: params.workspace }), reads(Accounts, fetch).me({})]),
	);
	return { workspaceId: params.workspace, members: members.items, invitations: members.invitations, myId: me.id };
};
