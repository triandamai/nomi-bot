import type { Words } from '#lib/i18n/index.ts';
import { Role } from '$proto/workspaces_pb.ts';

export const roleName = (words: Words, role: Role) =>
	({ [Role.OWNER]: words.settings.owner, [Role.ADMIN]: words.settings.admin })[role as number] ?? words.settings.member;

export const roleHelp = (words: Words, role: Role) =>
	({ [Role.OWNER]: words.settings.ownerHelp, [Role.ADMIN]: words.settings.adminHelp })[role as number] ?? words.settings.memberHelp;

export const manages = (role: Role) => role === Role.ADMIN || role === Role.OWNER;

/** Nobody can make someone more than they are themself. */
export const rolesToGive = (mine: Role) => [Role.MEMBER, Role.ADMIN, Role.OWNER].filter((role) => role <= mine);

/** An owner can only be changed by another owner, and nobody changes themself. */
export const canChange = (mine: { id: string; role: Role }, member: { userId: string; role: Role }) =>
	manages(mine.role) && member.userId !== mine.id && (mine.role === Role.OWNER || member.role !== Role.OWNER);
