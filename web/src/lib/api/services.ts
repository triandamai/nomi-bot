import { Accounts } from '$proto/accounts_pb.ts';
import { Admin } from '$proto/admin_pb.ts';
import { Agents } from '$proto/agents_pb.ts';
import { Approvals } from '$proto/approvals_pb.ts';
import { Channels } from '$proto/channels_pb.ts';
import { Deliverables } from '$proto/deliverables_pb.ts';
import { Files } from '$proto/files_pb.ts';
import { Messages } from '$proto/messages_pb.ts';
import { Plugins } from '$proto/plugins_pb.ts';
import { Projects } from '$proto/projects_pb.ts';
import { Runtimes } from '$proto/runtimes_pb.ts';
import { Scout } from '$proto/scout_pb.ts';
import { Tasks } from '$proto/tasks_pb.ts';
import { Threads } from '$proto/threads_pb.ts';
import { Workspaces } from '$proto/workspaces_pb.ts';
import { writes } from './client.ts';

/** For changing something from a component. Add the service of a new feature here. */
export const api = {
	accounts: writes(Accounts),
	admin: writes(Admin),
	agents: writes(Agents),
	approvals: writes(Approvals),
	channels: writes(Channels),
	deliverables: writes(Deliverables),
	files: writes(Files),
	messages: writes(Messages),
	plugins: writes(Plugins),
	projects: writes(Projects),
	runtimes: writes(Runtimes),
	scout: writes(Scout),
	tasks: writes(Tasks),
	threads: writes(Threads),
	workspaces: writes(Workspaces),
};
