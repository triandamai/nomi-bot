import { expect, test } from 'vitest';
import { Role } from '$proto/workspaces_pb.ts';
import { canChange, rolesToGive } from './roles.ts';

test('who may change whom', () => {
	const can = (mine: Role, theirs: Role, userId = 'budi') => canChange({ id: 'ayu', role: mine }, { userId, role: theirs });
	expect([can(Role.OWNER, Role.OWNER), can(Role.ADMIN, Role.ADMIN), can(Role.ADMIN, Role.MEMBER)]).toEqual([true, true, true]);
	expect([can(Role.ADMIN, Role.OWNER), can(Role.MEMBER, Role.MEMBER), can(Role.OWNER, Role.MEMBER, 'ayu')]).toEqual([false, false, false]);
	expect(rolesToGive(Role.ADMIN)).toEqual([Role.MEMBER, Role.ADMIN]);
});
