import { expect, test } from 'vitest';
import { ADMIN_ROLES, WORKSPACE_PERMISSIONS, parseConfigJson } from './api.ts';

test('parseConfigJson parses JSON objects safely and ignores malformed or non-object inputs', () => {
	expect(parseConfigJson('{"client_id":"abc","website_url":"https://example.com"}')).toEqual({
		client_id: 'abc',
		website_url: 'https://example.com',
	});
	expect(parseConfigJson('not json')).toEqual({});
	expect(parseConfigJson('[1,2,3]')).toEqual({});
});

test('admin and workspace RBAC constants match backend enum names', () => {
	expect(ADMIN_ROLES).toEqual(['viewer', 'support', 'admin', 'super_admin']);
	expect(WORKSPACE_PERMISSIONS).toContain('manage_roles');
	expect(WORKSPACE_PERMISSIONS).toContain('read_data');
});
