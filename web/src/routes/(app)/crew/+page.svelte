<script lang="ts">
	import { useI18n } from '#lib/i18n/index.ts';
	import Empty from '#lib/ui/blocks/Empty.svelte';

	const i18n = useI18n();
</script>

<div><Empty icon="users" title={i18n.words.crew.chooseConversation} /></div>

<style>
	div {
		display: grid;
		place-items: center;
		height: 100%;
	}
</style>
