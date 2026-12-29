import { reads } from '#lib/api/client.ts';
import { maybe } from '#lib/api/load.ts';
import { loadFiles } from '#lib/features/files/recordFiles.svelte.ts';
import { Approvals } from '$proto/approvals_pb.ts';
import { Messages } from '$proto/messages_pb.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, parent, depends }) => {
	depends('live:changes');
	const { workspace, agents, channels } = await parent();
	const agent = agents.find((a) => a.id === params.id);
	const channel = channels.find((c) => c.id === params.id);
	const title = agent?.name ?? channel?.name ?? '';
	const [messages, approvals, files] = await Promise.all([
		maybe(reads(Messages, fetch).list({ workspaceId: workspace.id, conversationId: params.id, threadId: 'main' })),
		maybe(reads(Approvals, fetch).list({ workspaceId: workspace.id, status: 'pending', conversationId: params.id })),
		loadFiles(fetch, workspace.id, params.id).catch(() => null),
	]);
	return {
		workspaceId: workspace.id,
		conversationId: params.id,
		title,
		messages: messages.value?.items ?? [],
		approvals: approvals.value?.items ?? [],
		files,
		problem: messages.refused ?? approvals.refused ?? null,
	};
};
