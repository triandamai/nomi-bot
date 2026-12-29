<!-- Where the computer's app sends the browser, which can't close its own page. -->
<script lang="ts">
	import { APP_NAME } from '#lib/app.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Empty from '#lib/ui/blocks/Empty.svelte';

	const i18n = useI18n();
	const words = $derived(i18n.words.signedInApp);
</script>

<svelte:head><title>{APP_NAME}</title></svelte:head>

<main>
	<Empty heading="h1" icon="check" title={words.title} text={words.text} />
</main>
