<script lang="ts">
	import { APP_NAME } from '#lib/app.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Button from '#lib/ui/primitives/Button.svelte';

	let { data } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.home);
</script>

<svelte:head>
	<title>{APP_NAME}</title>
	<meta name="description" content={words.text} />
	<meta property="og:title" content={APP_NAME} />
	<meta property="og:description" content={words.text} />
</svelte:head>

<div class="page">
	<header>
		<img src="/icon.svg" alt="" width="24" height="24" />
		<span>{APP_NAME}</span>
		{#if !data.signedIn}<Button text={i18n.words.account.signIn} variant="quiet" href="/sign-in" />{/if}
	</header>
	<main>
		<h1>{words.title}</h1>
		<p>{words.text}</p>
		{#if data.signedIn}
			<Button text={words.open} href="/home" />
		{:else}
			<Button text={words.start} href="/sign-in?create" />
		{/if}
		<ul>
			{#each words.more as { title, text } (title)}
				<li>
					<h2>{title}</h2>
					<p>{text}</p>
				</li>
			{/each}
		</ul>
	</main>
</div>

<style>
	.page {
		max-width: 960px;
		margin: 0 auto;
		padding: 0 24px 64px;
	}

	header {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 64px;
		font-weight: var(--ui-weight-medium);
	}

	header span {
		flex: 1;
	}

	/* Its words end where the page does. */
	header :global(a) {
		margin-right: -16px;
	}

	main {
		display: grid;
		justify-items: start;
		gap: 16px;
		padding-top: 64px;
	}

	h1 {
		max-width: 16em;
		font-size: 32px;
		line-height: 1.2;
		letter-spacing: -0.01em;
		text-wrap: balance;
	}

	/* So that a sentence stays on one line. */
	@media (max-width: 360px) {
		h1 {
			font-size: 28px;
		}
	}

	main > p {
		max-width: 480px;
		margin-bottom: 8px;
		color: var(--ui-text-2);
		text-wrap: pretty;
	}

	ul {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 240px), 1fr));
		gap: 24px;
		width: 100%;
		margin-top: 48px;
		padding-top: 24px;
		border-top: 1px solid var(--ui-border);
	}

	li {
		display: grid;
		align-content: start;
		gap: 4px;
	}

	li p {
		color: var(--ui-text-2);
	}
</style>
