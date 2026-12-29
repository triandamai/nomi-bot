<script lang="ts">
	import type { Snippet } from 'svelte';

	/** Content in a column that stays readable on a wide screen. */
	let { gap = 24, children }: { gap?: 16 | 24; children: Snippet } = $props();
</script>

<div style:gap="{gap}px">{@render children()}</div>

<style>
	div {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		max-width: 640px;
		margin: 0 auto;
		padding: 16px;
	}
</style>
