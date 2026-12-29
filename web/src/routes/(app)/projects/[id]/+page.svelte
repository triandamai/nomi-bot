<script lang="ts">
	import ProjectDetail from '#lib/features/projects/ProjectDetail.svelte';
	import { useI18n } from '#lib/i18n/index.ts';
	import Empty from '#lib/ui/blocks/Empty.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';

	let { data } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.projects);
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
	{#key data.project.id}
		<ProjectDetail
			workspaceId={data.workspaceId}
			project={data.project}
			tasks={data.tasks}
			loadedFiles={data.files}
			problem={data.problem}
		/>
	{/key}
{/if}

<style>
	.center {
		display: grid;
		place-items: center;
		height: 100%;
		padding: 16px;
	}
</style>
