import { reads } from '#lib/api/client.ts';
import { maybe } from '#lib/api/load.ts';
import { Projects } from '$proto/projects_pb.ts';
import type { LayoutLoad } from './$types';

export const load: LayoutLoad = async ({ fetch, parent, depends }) => {
	depends('live:changes');
	const { workspace } = await parent();
	const result = await maybe(reads(Projects, fetch).list({ workspaceId: workspace.id }));
	return {
		workspaceId: workspace.id,
		projects: result.value?.items ?? [],
		problem: result.refused ?? null,
	};
};
