<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { refresh } from '#lib/api/refresh.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import { APP_NAME } from '#lib/app.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import { newId } from '#lib/id.ts';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Empty from '#lib/ui/blocks/Empty.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Field from '#lib/ui/primitives/Field.svelte';
	import IconButton from '#lib/ui/primitives/IconButton.svelte';
	import Dialog from '#lib/ui/shells/Dialog.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';
	import TwoPanes from '#lib/ui/shells/TwoPanes.svelte';

	let { data, children } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.crew);
	const task = new Task<'create'>();

	let dialogOpen = $state(false);
	let crewName = $state('');
	let purpose = $state('');

	const createCrew = () =>
		task.run('create', async () => {
			if (!crewName.trim() || !purpose.trim()) return;
			const id = newId();
			const created = await api.agents.createFromPurpose({
				id,
				workspaceId: data.workspaceId,
				name: crewName.trim(),
				purpose: purpose.trim(),
			});
			crewName = '';
			purpose = '';
			dialogOpen = false;
			await refresh('live:changes');
			await goto(`/crew/${created.id}`);
		});
</script>

<svelte:head><title>{words.crew} – {APP_NAME}</title></svelte:head>

<TwoPanes open={page.params.id !== undefined}>
	{#snippet list()}
		<Screen title={words.crew}>
			{#snippet actions()}
				<IconButton icon="plus" label={words.newFromPurpose} onclick={() => (dialogOpen = true)} />
			{/snippet}
			{#if data.agents.length === 0 && data.channels.length === 0 && !data.problem}
				<Empty icon="users" title={words.emptyTitle} text={words.emptyText}>
					{#snippet action()}<Button text={words.newFromPurpose} icon="plus" onclick={() => (dialogOpen = true)} />{/snippet}
				</Empty>
			{:else}
				<Page gap={16}>
					{#if data.problem}
						<Notice text={i18n.reason(data.problem)} tone="danger" />
					{/if}
					{#if data.agents.length > 0}
						<Card title={words.agents}>
							{#each data.agents as agent (agent.id)}
								<Row
									title={agent.name}
									detail={agent.title || undefined}
									icon="users"
									chosen={page.params.id === agent.id}
									href="/crew/{agent.id}"
								>
									{#snippet end()}
										{#if agent.phase && agent.phase !== 'idle'}
											<Badge text={agent.phase} tone="accent" />
										{/if}
									{/snippet}
								</Row>
							{/each}
						</Card>
					{/if}
					{#if data.channels.length > 0}
						<Card title={words.channels}>
							{#each data.channels as channel (channel.id)}
								<Row
									title={channel.name}
									detail={channel.topic || undefined}
									icon="notes"
									chosen={page.params.id === channel.id}
									href="/crew/{channel.id}"
								/>
							{/each}
						</Card>
					{/if}
				</Page>
			{/if}
		</Screen>
	{/snippet}
	{@render children()}
</TwoPanes>

{#if dialogOpen}
	<Dialog title={words.newFromPurpose} onclose={() => (dialogOpen = false)} onsubmit={createCrew}>
		<Field label={words.name} bind:value={crewName} />
		<Field label={words.purpose} bind:value={purpose} />
		{#snippet actions()}
			<Button text={i18n.words.ui.cancel} variant="secondary" onclick={() => (dialogOpen = false)} />
			<Button text={words.create} type="submit" busy={task.busy === 'create'} />
		{/snippet}
	</Dialog>
{/if}

{#if task.refused}
	{#key task.refused}<Toast text={i18n.reason(task.refused.key)} ongone={() => task.forget()} />{/key}
{/if}
