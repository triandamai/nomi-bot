<script lang="ts">
	import { page } from '$app/state';
	import { APP_NAME } from '#lib/app.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Empty from '#lib/ui/blocks/Empty.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';

	const i18n = useI18n();
	const missing = $derived(page.status === 404);
	const title = $derived(missing ? i18n.words.missing.title : i18n.reason(page.error?.message ?? 'other'));
</script>

<svelte:head><title>{APP_NAME}</title></svelte:head>

<main>
	<Empty heading="h1" icon={missing ? 'search' : 'alert'} {title} text={missing ? i18n.words.missing.text : undefined}>
		{#snippet action()}
			{#if missing}
				<Button text={i18n.words.missing.start} variant="secondary" href="/" />
			{:else}
				<Button text={i18n.words.ui.tryAgain} variant="secondary" onclick={() => location.reload()} />
			{/if}
		{/snippet}
	</Empty>
</main>
