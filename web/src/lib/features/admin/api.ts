export type AdminRole = 'viewer' | 'support' | 'admin' | 'super_admin';

export const ADMIN_ROLES: readonly AdminRole[] = ['viewer', 'support', 'admin', 'super_admin'];

export type WorkspacePermission =
	| 'read_data'
	| 'write_data'
	| 'manage_members'
	| 'manage_invitations'
	| 'manage_workspace'
	| 'manage_roles'
	| 'delete_workspace';

export const WORKSPACE_PERMISSIONS: readonly WorkspacePermission[] = [
	'read_data',
	'write_data',
	'manage_members',
	'manage_invitations',
	'manage_workspace',
	'manage_roles',
	'delete_workspace',
];

export interface AdminProfile {
	userId: string;
	role: string;
	permissions: string[];
}

/** Parses a provider's JSON config string from Protobuf safely into a plain record. */
export function parseConfigJson(raw: string): Record<string, unknown> {
	try {
		const parsed = JSON.parse(raw);
		return parsed && typeof parsed === 'object' && !Array.isArray(parsed) ? (parsed as Record<string, unknown>) : {};
	} catch {
		return {};
	}
}
