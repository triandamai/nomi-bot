import { reads } from '#lib/api/client.ts';
import { maybe } from '#lib/api/load.ts';
import { Accounts } from '$proto/accounts_pb.ts';
import { Workspaces } from '$proto/workspaces_pb.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, depends }) => {
	depends('live:account', 'app:settings');
	const accounts = reads(Accounts, fetch);
	const [me, devices, invitations] = await Promise.all([
		maybe(accounts.me({})),
		maybe(accounts.listDevices({})),
		maybe(reads(Workspaces, fetch).myInvitations({})),
	]);
	return {
		me: me.value,
		devices: devices.value?.items.sort((a, b) => Number(b.current) - Number(a.current)),
		invitations: invitations.value?.items ?? [],
		refused: me.refused ?? devices.refused ?? invitations.refused,
	};
};
