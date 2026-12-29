<script lang="ts">
	import { goto } from '$app/navigation';
	import { refresh } from '#lib/api/refresh.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import { APP_NAME } from '#lib/app.ts';
	import ConfirmDialog from '#lib/features/settings/ConfirmDialog.svelte';
	import InviteDialog from '#lib/features/settings/InviteDialog.svelte';
	import MemberDialog from '#lib/features/settings/MemberDialog.svelte';
	import { canChange, manages, roleName } from '#lib/features/settings/roles.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Icon from '#lib/ui/primitives/Icon.svelte';
	import IconButton from '#lib/ui/primitives/IconButton.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import { Role, type Member } from '$proto/workspaces_pb.ts';

	let { data } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.settings);
	const task = new Task<string>();

	const workspace = $derived(data.workspaces.find(({ id }) => id === data.workspaceId));
	const mine = $derived({ id: data.myId, role: workspace?.role ?? Role.MEMBER });

	type Asking = { what: 'invite' } | { what: 'leave' } | { what: 'change' | 'remove'; member: Member };
	let asking = $state.raw<Asking | null>(null);
	const ask = (next: Asking | null) => {
		task.forget();
		asking = next;
	};
	const close = () => ask(null);
	/** Does it, reads the members again and closes the dialog. */
	const change = (name: string, work: () => Promise<unknown>) =>
		task.run(name, async () => {
			await work();
			await refresh('app:members');
			asking = null;
		});
</script>

<svelte:head><title>{words.members} – {APP_NAME}</title></svelte:head>

<Screen title={words.members} back="/settings">
	{#snippet actions()}
		{#if manages(mine.role)}<IconButton icon="plus" label={words.invite} onclick={() => ask({ what: 'invite' })} />{/if}
	{/snippet}
	<Page>
		{#if task.refused && !asking}<Notice text={i18n.reason(task.refused.key)} />{/if}
		<Card>
			{#each data.members as member (member.userId)}
				{const changeable = $derived(canChange(mine, member))}
				<Row title={member.name} detail={member.email} onclick={changeable ? () => ask({ what: 'change', member }) : undefined}>
					{#snippet end()}
						<Badge text={roleName(i18n.words, member.role)} />
						{#if changeable}<Icon name="chevronRight" />{/if}
					{/snippet}
				</Row>
			{/each}
		</Card>
		{#if data.invitations.length}
			<Card title={words.invited}>
				{#each data.invitations as invitation (invitation.id)}
					<Row title={invitation.email} detail={roleName(i18n.words, invitation.role)}>
						{#snippet end()}
							<IconButton
								icon="close"
								label={words.cancelInvitation(invitation.email)}
								enabled={task.busy === null}
								class="at-edge"
								onclick={() =>
									change(invitation.id, () =>
										api.workspaces.cancelInvitation({ workspaceId: data.workspaceId, invitationId: invitation.id }),
									)}
							/>
						{/snippet}
					</Row>
				{/each}
			</Card>
		{/if}
		<Button text={words.leave} variant="secondary" onclick={() => ask({ what: 'leave' })} />
	</Page>
</Screen>

{#if asking?.what === 'invite'}
	<InviteDialog
		{task}
		onclose={close}
		onsend={(email, role) =>
			change('invite', () => api.workspaces.invite({ workspaceId: data.workspaceId, email, role, language: i18n.language }))}
	/>
{:else if asking?.what === 'change'}
	{const { member } = $derived(asking)}
	<MemberDialog
		{member}
		mine={mine.role}
		{task}
		onclose={() => asking?.what === 'change' && close()}
		onremove={() => ask({ what: 'remove', member })}
		onsave={(role) =>
			change('role', async () => {
				if (role !== member.role) await api.workspaces.changeRole({ workspaceId: data.workspaceId, userId: member.userId, role });
			})}
	/>
{:else if asking?.what === 'remove'}
	{const { member } = $derived(asking)}
	<ConfirmDialog
		title={words.removeTitle(member.name)}
		text={words.removeText}
		button={words.removeShort}
		{task}
		onclose={close}
		onyes={() => change('remove', () => api.workspaces.removeMember({ workspaceId: data.workspaceId, userId: member.userId }))}
	/>
{:else if asking?.what === 'leave'}
	<ConfirmDialog
		title={words.leaveTitle(workspace?.name ?? '')}
		text={words.leaveText}
		button={words.leaveShort}
		{task}
		onclose={close}
		onyes={() =>
			task.run('leave', async () => {
				await api.workspaces.leave({ workspaceId: data.workspaceId });
				await goto('/settings', { refreshAll: true });
			})}
	/>
{/if}
