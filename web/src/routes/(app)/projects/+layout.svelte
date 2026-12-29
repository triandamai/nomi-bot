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
	const words = $derived(i18n.words.projects);
	const task = new Task<'create'>();

	let dialogOpen = $state(false);
	let newName = $state('');
	let newDesc = $state('');

	const createProject = () =>
		task.run('create', async () => {
			const name = newName.trim();
			if (!name) return;
			const id = newId();
			await api.projects.create({
				id,
				workspaceId: data.workspaceId,
				name,
				description: newDesc.trim(),
			});
			newName = '';
			newDesc = '';
			dialogOpen = false;
			await refresh('live:changes');
			await goto(`/projects/${id}`);
		});
</script>

<svelte:head><title>{words.projects} – {APP_NAME}</title></svelte:head>

<TwoPanes open={page.params.id !== undefined}>
	{#snippet list()}
		<Screen title={words.projects}>
			{#snippet actions()}
				<IconButton icon="plus" label={words.newProject} onclick={() => (dialogOpen = true)} />
			{/snippet}
			{#if data.projects.length === 0 && !data.problem}
				<Empty icon="folder" title={words.emptyTitle} text={words.emptyText}>
					{#snippet action()}<Button text={words.newProject} icon="plus" onclick={() => (dialogOpen = true)} />{/snippet}
				</Empty>
			{:else}
				<Page gap={16}>
					{#if data.problem}
						<Notice text={i18n.reason(data.problem)} tone="danger" />
					{/if}
					{#if data.projects.length > 0}
						<Card>
							{#each data.projects as project (project.id)}
								<Row
									title={project.name}
									detail={project.description || undefined}
									icon="folder"
									chosen={page.params.id === project.id}
									href="/projects/{project.id}"
								>
									{#snippet end()}
										{#if project.status}<Badge text={project.status} />{/if}
									{/snippet}
								</Row>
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
	<Dialog title={words.newProject} onclose={() => (dialogOpen = false)} onsubmit={createProject}>
		<Field label={words.projectName} bind:value={newName} />
		<Field label={words.description} bind:value={newDesc} />
		{#snippet actions()}
			<Button text={i18n.words.ui.cancel} variant="secondary" onclick={() => (dialogOpen = false)} />
			<Button text={words.create} type="submit" busy={task.busy === 'create'} />
		{/snippet}
	</Dialog>
{/if}

{#if task.refused}
	{#key task.refused}<Toast text={i18n.reason(task.refused.key)} ongone={() => task.forget()} />{/key}
{/if}
