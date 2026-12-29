import { reads } from '#lib/api/client.ts';
import { maybe } from '#lib/api/load.ts';
import { Agents } from '$proto/agents_pb.ts';
import { Channels } from '$proto/channels_pb.ts';
import type { LayoutLoad } from './$types';

export const load: LayoutLoad = async ({ fetch, parent, depends }) => {
	depends('live:changes');
	const { workspace } = await parent();
	const [agents, channels] = await Promise.all([
		maybe(reads(Agents, fetch).list({ workspaceId: workspace.id })),
		maybe(reads(Channels, fetch).list({ workspaceId: workspace.id })),
	]);
	return {
		workspaceId: workspace.id,
		agents: agents.value?.items ?? [],
		channels: channels.value?.items ?? [],
		problem: agents.refused ?? channels.refused ?? null,
	};
};
