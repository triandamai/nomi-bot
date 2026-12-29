<script lang="ts">
	import type { Snippet } from 'svelte';

	/** One thing to do, in the middle: signing in, for example. */
	let { title, text, children }: { title: string; text?: string; children: Snippet } = $props();
</script>

<main>
	<div>
		<h1>{title}</h1>
		{#if text}<p>{text}</p>{/if}
	</div>
	{@render children()}
</main>

<style>
	main {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 24px;
		max-width: 400px;
		margin: 0 auto;
		padding: 64px 24px;
	}

	div {
		display: grid;
		gap: 4px;
	}

	h1 {
		font-size: var(--ui-text-lg);
		line-height: 1.3;
	}

	p {
		color: var(--ui-text-2);
		overflow-wrap: anywhere;
	}
</style>
