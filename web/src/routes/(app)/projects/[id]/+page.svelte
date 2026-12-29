<script lang="ts">
	import { untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { refresh } from '#lib/api/refresh.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import AddFiles from '#lib/features/files/AddFiles.svelte';
	import FileList from '#lib/features/files/FileList.svelte';
	import { RecordFiles } from '#lib/features/files/recordFiles.svelte.ts';
	import { useUploads } from '#lib/features/files/uploads.svelte.ts';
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
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';
	import type { Task as TaskRecord } from '$proto/tasks_pb.ts';

	let { data } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.projects);
	const uploads = useUploads();
	const task = new Task<string>();

	const files = $derived(
		data.project
			? untrack(() => new RecordFiles({ workspaceId: data.workspaceId, feature: 'projects', id: data.project!.id }, data.files, uploads))
			: null,
	);

	let taskTitle = $state('');
	let instruction = $state('');

	const addTask = () =>
		task.run('task', async () => {
			if (!data.project || !taskTitle.trim()) return;
			await api.tasks.create({
				id: newId(),
				workspaceId: data.workspaceId,
				projectId: data.project.id,
				title: taskTitle.trim(),
				description: '',
				priority: 'normal',
			});
			taskTitle = '';
			await refresh('live:changes');
		});

	const toggleTask = (item: TaskRecord) =>
		task.run(item.id, async () => {
			const nextStatus = item.status === 'succeeded' ? 'todo' : 'succeeded';
			await api.tasks.update({
				id: item.id,
				baseVersion: item.version,
				status: nextStatus,
			});
			await refresh('live:changes');
		});

	const assignWork = () =>
		task.run('assign', async () => {
			if (!data.project || !instruction.trim()) return;
			await api.projects.assignWork({
				workspaceId: data.workspaceId,
				projectId: data.project.id,
				instruction: instruction.trim(),
			});
			instruction = '';
			await refresh('live:changes');
		});

	const deleteProject = () =>
		task.run('delete', async () => {
			if (!data.project) return;
			await api.projects.delete({ id: data.project.id });
			await refresh('live:changes');
			await goto('/projects');
		});
</script>

{#if !data.project}
	<Screen title={data.problem ? i18n.reason(data.problem) : words.gone} titled="spoken" back="/projects" backOn="narrow">
		<div class="center">
			{#if data.problem}
				<Notice text={i18n.reason(data.problem)} tone="danger" />
			{:else}
				<Empty icon="folder" title={words.gone} text={words.goneText} />
			{/if}
		</div>
	</Screen>
{:else}
	<Screen title={data.project.name} back="/projects" backOn="narrow">
		{#snippet actions()}
			{#if files?.canAdd}<AddFiles onchoose={(picked) => files.add(picked)} />{/if}
			<IconButton icon="trash" label={words.delete} onclick={deleteProject} />
		{/snippet}
		<Page gap={16}>
			{#if data.problem}
				<Notice text={i18n.reason(data.problem)} tone="danger" />
			{/if}
			<Card title={words.assignWork}>
				<div class="form">
					<Field label={words.assignHint} bind:value={instruction} />
					<Button text={words.assignWork} busy={task.busy === 'assign'} onclick={assignWork} />
				</div>
			</Card>
			<Card title={words.tasks}>
				{#each data.tasks as item (item.id)}
					<Row
						title={item.title}
						icon={item.status === 'succeeded' ? 'check' : 'folder'}
						onclick={() => toggleTask(item)}
					>
						{#snippet end()}<Badge text={item.status} tone={item.status === 'succeeded' ? 'accent' : 'neutral'} />{/snippet}
					</Row>
				{/each}
				<div class="form">
					<Field label={words.taskTitle} bind:value={taskTitle} />
					<Button text={words.addTask} variant="secondary" busy={task.busy === 'task'} onclick={addTask} />
				</div>
			</Card>
			{#if files}
				<FileList {files} />
			{/if}
		</Page>
	</Screen>
{/if}

{#if task.refused}
	{#key task.refused}<Toast text={i18n.reason(task.refused.key)} ongone={() => task.forget()} />{/key}
{/if}

<style>
	.center {
		display: grid;
		place-items: center;
		height: 100%;
		padding: 16px;
	}

	.form {
		display: grid;
		gap: 12px;
		padding: 16px;
	}
</style>
