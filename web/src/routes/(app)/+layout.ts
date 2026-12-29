import { reads } from '#lib/api/client.ts';
import { needed } from '#lib/api/load.ts';
import { Workspaces } from '$proto/workspaces_pb.ts';
import type { LayoutLoad } from './$types';

export const load: LayoutLoad = async ({ fetch, data, depends }) => {
	depends('live:account');
	const { items: workspaces } = await needed(reads(Workspaces, fetch).list({}));
	const workspace =
		workspaces.find(({ id }) => id === data.chosenWorkspace) ?? workspaces.find(({ personal }) => personal) ?? workspaces[0]!;
	return { workspaces, workspace, takesFiles: data.takesFiles, isAdmin: data.isAdmin };
};
