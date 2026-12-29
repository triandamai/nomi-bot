<script lang="ts">
	import { refreshAll } from '$app/navigation';
	import { refresh } from '#lib/api/refresh.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import { APP_NAME } from '#lib/app.ts';
	import ConfirmDialog from '#lib/features/settings/ConfirmDialog.svelte';
	import NameDialog from '#lib/features/settings/NameDialog.svelte';
	import { useI18n } from '#lib/i18n/index.ts';
	import { remember, type Theme } from '#lib/look.ts';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Choice from '#lib/ui/primitives/Choice.svelte';
	import Icon from '#lib/ui/primitives/Icon.svelte';
	import IconButton from '#lib/ui/primitives/IconButton.svelte';
	import Dialog from '#lib/ui/shells/Dialog.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';

	let { data } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.settings);
	const task = new Task<string>();

	let open = $state<'name' | 'workspaces' | 'new-workspace' | 'sign-out' | null>(null);
	const show = (what: typeof open) => {
		task.forget();
		open = what;
	};
	const close = () => show(null);

	const kind = (workspace: { personal: boolean }) => (workspace.personal ? words.personal : words.shared);
	const choose = async (id: string) => {
		remember('workspace', id);
		await refreshAll();
	};
	const refused = $derived(data.refused ?? (open === null ? task.refused?.key : undefined));
	const platformIcon = (platform: string) => (platform === 'android' || platform === 'ios' ? 'phone' : 'computer');
</script>

<svelte:head><title>{words.settings} – {APP_NAME}</title></svelte:head>

<Screen title={words.settings}>
	<Page>
		{#if refused}
			<Notice text={i18n.reason(refused)}>
				{#snippet actions()}
					<Button
						text={i18n.words.ui.tryAgain}
						variant="secondary"
						onclick={() => {
							task.forget();
							void refresh('app:settings');
						}}
					/>
				{/snippet}
			</Notice>
		{/if}
		{#each data.invitations as invitation (invitation.id)}
			<Notice text={words.invitedYou(invitation.workspaceName)} tone="accent" icon="mail">
				{#snippet actions()}
					<Button
						text={words.join}
						busy={task.busy === invitation.id}
						onclick={() =>
							task.run(invitation.id, async () => choose((await api.workspaces.acceptInvitation({ invitationId: invitation.id })).id))}
					/>
				{/snippet}
			</Notice>
		{/each}
		<Card title={words.workspace}>
			<Row title={data.workspace.name} detail={kind(data.workspace)} onclick={() => show('workspaces')}>
				{#snippet end()}<Icon name="chevronsUpDown" />{/snippet}
			</Row>
			{#if !data.workspace.personal}
				<Row title={words.members} href="/settings/members/{data.workspace.id}">
					{#snippet end()}<Icon name="chevronRight" />{/snippet}
				</Row>
			{/if}
		</Card>
		{#if data.me}
			<Card title={words.you}>
				<Row title={data.me.name} detail={data.me.email} onclick={() => show('name')}>
					{#snippet end()}<Icon name="chevronRight" />{/snippet}
				</Row>
			</Card>
		{/if}
		<Card title={words.look}>
			<div class="look">
				<div>
					<span>{words.theme}</span>
					<Choice
						label={words.theme}
						value={data.theme}
						options={[
							{ value: 'system' as Theme, text: words.themeSystem },
							{ value: 'light', text: words.themeLight },
							{ value: 'dark', text: words.themeDark },
						]}
						onchange={(theme) => {
							remember('theme', theme === 'system' ? null : theme);
							void refreshAll();
						}}
					/>
				</div>
				<div>
					<span>{words.language}</span>
					<!-- Each in its own words, so anyone can find theirs. -->
					<Choice
						label={words.language}
						value={data.languageChosen ? data.language : 'system'}
						options={[
							{ value: 'system', text: words.languageSystem },
							{ value: 'en', text: 'English' },
							{ value: 'id', text: 'Indonesia' },
						]}
						onchange={(language) => {
							remember('language', language === 'system' ? null : language);
							void refreshAll();
						}}
					/>
				</div>
			</div>
		</Card>
		{#if data.devices}
			<Card title={words.devices}>
				{#each data.devices as device (device.id)}
					<Row title={device.name} icon={platformIcon(device.platform)}>
						{#snippet end()}
							{#if device.current}
								<Badge text={words.thisDevice} tone="accent" />
							{:else}
								<IconButton
									icon="close"
									label={words.signOutDevice(device.name)}
									enabled={task.busy === null}
									class="at-edge"
									onclick={() =>
										task.run(device.id, async () => {
											await api.accounts.signOutDevice({ id: device.id });
											await refresh('app:settings');
										})}
								/>
							{/if}
						{/snippet}
					</Row>
				{/each}
			</Card>
		{/if}
		<Button text={words.signOut} variant="secondary" onclick={() => show('sign-out')} />
	</Page>
</Screen>

{#if open === 'name'}
	<NameDialog
		title={words.name}
		label={words.name}
		button={words.save}
		start={data.me?.name}
		{task}
		onclose={close}
		onsave={(name) =>
			task.run('save', async () => {
				await api.accounts.updateMe({ name });
				await refresh('app:settings');
				close();
			})}
	/>
{:else if open === 'new-workspace'}
	<NameDialog
		title={words.newWorkspace}
		label={words.workspaceName}
		button={words.create}
		{task}
		onclose={close}
		onsave={(name) =>
			task.run('create', async () => {
				await choose((await api.workspaces.create({ name })).id);
				close();
			})}
	/>
{:else if open === 'workspaces'}
	<Dialog title={words.workspace} onclose={() => open === 'workspaces' && close()}>
		<Card>
			{#each data.workspaces as workspace (workspace.id)}
				{const chosen = $derived(workspace.id === data.workspace.id)}
				<Row
					title={workspace.name}
					detail={kind(workspace)}
					{chosen}
					onclick={async () => {
						await choose(workspace.id);
						close();
					}}
				>
					{#snippet end()}{#if chosen}<span class="check"><Icon name="check" /></span>{/if}{/snippet}
				</Row>
			{/each}
		</Card>
		{#snippet actions()}
			<Button text={words.newWorkspace} variant="secondary" icon="plus" onclick={() => show('new-workspace')} />
		{/snippet}
	</Dialog>
{:else if open === 'sign-out'}
	<ConfirmDialog
		title={words.signOutTitle}
		text={words.signOutText}
		button={words.signOut}
		{task}
		onclose={close}
		onyes={() =>
			task.run('sign-out', async () => {
				await api.accounts.signOut({});
				remember('workspace', null);
				location.assign('/');
			})}
	/>
{/if}

<style>
	.look {
		display: grid;
		gap: 16px;
		padding: 16px;
	}

	.look > div {
		display: grid;
		gap: 8px;
	}

	.look span {
		color: var(--ui-text-2);
		font-size: var(--ui-text-sm);
		font-weight: var(--ui-weight-medium);
	}

	.check {
		color: var(--ui-accent-text);
	}

	:global(.at-edge) {
		margin-right: -8px;
	}
</style>
