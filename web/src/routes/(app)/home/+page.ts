import { reads } from '#lib/api/client.ts';
import { maybe } from '#lib/api/load.ts';
import { Agents } from '$proto/agents_pb.ts';
import { Approvals } from '$proto/approvals_pb.ts';
import { Projects } from '$proto/projects_pb.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent, depends }) => {
	depends('live:changes');
	const { workspace } = await parent();
	const [approvals, projects, agents] = await Promise.all([
		maybe(reads(Approvals, fetch).list({ workspaceId: workspace.id, status: 'pending' })),
		maybe(reads(Projects, fetch).list({ workspaceId: workspace.id })),
		maybe(reads(Agents, fetch).list({ workspaceId: workspace.id })),
	]);
	return {
		approvals: approvals.value?.items ?? [],
		projectCount: projects.value?.items.length ?? 0,
		crewCount: agents.value?.items.length ?? 0,
		problem: approvals.refused ?? projects.refused ?? agents.refused ?? null,
	};
};
