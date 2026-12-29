import { reads } from '#lib/api/client.ts';
import { maybe } from '#lib/api/load.ts';
import { loadFiles } from '#lib/features/files/recordFiles.svelte.ts';
import { Projects } from '$proto/projects_pb.ts';
import { Tasks } from '$proto/tasks_pb.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, params, parent, depends }) => {
	depends('live:changes');
	const { workspace } = await parent();
	const [project, tasks, files] = await Promise.all([
		maybe(reads(Projects, fetch).get({ workspaceId: workspace.id, ids: [params.id] })),
		maybe(reads(Tasks, fetch).list({ workspaceId: workspace.id, projectId: params.id })),
		loadFiles(fetch, workspace.id, params.id).catch(() => null),
	]);
	return {
		workspaceId: workspace.id,
		project: project.value?.items[0] ?? null,
		tasks: tasks.value?.items ?? [],
		files,
		problem: project.refused ?? tasks.refused ?? null,
	};
};
