<script lang="ts">
	import type { Snippet } from 'svelte';

	/** Rows and dividers. Everything in it brings its own padding. */
	let { title, children }: { title?: string; children: Snippet } = $props();
</script>

<section>
	{#if title}<h2>{title}</h2>{/if}
	<div>{@render children()}</div>
</section>

<style>
	section {
		display: grid;
		gap: 8px;
		min-width: 0;
	}

	div {
		overflow: hidden;
		border: 1px solid var(--ui-border);
		border-radius: var(--ui-r-lg);
		background: var(--ui-surface);
	}

	div > :global(* + *) {
		border-top: 1px solid var(--ui-border);
	}
</style>
