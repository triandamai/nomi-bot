<script lang="ts">
	import { useI18n } from '#lib/i18n/index.ts';
	import Empty from '#lib/ui/blocks/Empty.svelte';

	const i18n = useI18n();
</script>

<div><Empty icon="folder" title={i18n.words.projects.chooseProject} /></div>

<style>
	div {
		display: grid;
		place-items: center;
		height: 100%;
	}
</style>
