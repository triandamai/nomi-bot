<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { useLive } from '#lib/api/context.ts';
	import { refresh } from '#lib/api/refresh.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import AddFiles from '#lib/features/files/AddFiles.svelte';
	import FileList from '#lib/features/files/FileList.svelte';
	import { RecordFiles, type LoadedFiles } from '#lib/features/files/recordFiles.svelte.ts';
	import { useUploads } from '#lib/features/files/uploads.svelte.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import { newId } from '#lib/id.ts';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Field from '#lib/ui/primitives/Field.svelte';
	import IconButton from '#lib/ui/primitives/IconButton.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';
	import type { Project } from '$proto/projects_pb.ts';
	import type { Task as TaskRecord } from '$proto/tasks_pb.ts';

	let {
		workspaceId,
		project,
		tasks,
		loadedFiles,
		problem,
	}: {
		workspaceId: string;
		project: Project;
		tasks: TaskRecord[];
		loadedFiles: LoadedFiles | null;
		problem: string | null;
	} = $props();

	const i18n = useI18n();
	const words = $derived(i18n.words.projects);
	const uploads = useUploads();
	const live = useLive();
	const task = new Task<string>();

	const files = untrack(() => new RecordFiles({ workspaceId, feature: 'projects', id: project.id }, loadedFiles, uploads));

	onMount(() =>
		live.listen(() => {
			if (loadedFiles) void files.refresh();
		}),
	);

	let taskTitle = $state('');
	let instruction = $state('');

	const addTask = () =>
		task.run('task', async () => {
			if (!taskTitle.trim()) return;
			await api.tasks.create({
				id: newId(),
				workspaceId,
				projectId: project.id,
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
			if (!instruction.trim()) return;
			await api.projects.assignWork({
				workspaceId,
				projectId: project.id,
				instruction: instruction.trim(),
			});
			instruction = '';
			await refresh('live:changes');
		});

	const deleteProject = () =>
		task.run('delete', async () => {
			await api.projects.delete({ id: project.id });
			await refresh('live:changes');
			await goto('/projects');
		});
</script>

<Screen title={project.name} back="/projects" backOn="narrow">
	{#snippet actions()}
		{#if files.canAdd}<AddFiles onchoose={(picked) => files.add(picked)} />{/if}
		<IconButton icon="trash" label={words.delete} onclick={deleteProject} />
	{/snippet}
	<Page gap={16}>
		{#if problem}
			<Notice text={i18n.reason(problem)} tone="danger" />
		{/if}
		<Card title={words.assignWork}>
			<div class="form">
				<Field label={words.assignHint} bind:value={instruction} />
				<Button text={words.assignWork} busy={task.busy === 'assign'} onclick={assignWork} />
			</div>
		</Card>
		<Card title={words.tasks}>
			{#each tasks as item (item.id)}
				<Row title={item.title} icon={item.status === 'succeeded' ? 'check' : 'folder'} onclick={() => toggleTask(item)}>
					{#snippet end()}<Badge text={item.status} tone={item.status === 'succeeded' ? 'accent' : 'neutral'} />{/snippet}
				</Row>
			{/each}
			<div class="form">
				<Field label={words.taskTitle} bind:value={taskTitle} />
				<Button text={words.addTask} variant="secondary" busy={task.busy === 'task'} onclick={addTask} />
			</div>
		</Card>
		<FileList {files} />
	</Page>
</Screen>

{#if task.refused}
	{#key task.refused}<Toast text={i18n.reason(task.refused.key)} ongone={() => task.forget()} />{/key}
{/if}

<style>
	.form {
		display: grid;
		gap: 12px;
		padding: 16px;
	}
</style>
