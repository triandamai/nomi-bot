<script lang="ts">
	import type { Snippet } from 'svelte';

	/** A list and what was opened from it: side by side, or one at a time on a phone. */
	let { open, list, children }: { open: boolean; list: Snippet; children: Snippet } = $props();
</script>

<div class={{ open }}>
	<div class="list">{@render list()}</div>
	<div class="detail">{@render children()}</div>
</div>

<style>
	div {
		min-width: 0;
		height: 100%;
	}

	.open > .list,
	div:not(.open) > .detail {
		display: none;
	}

	@media (min-width: 840px) {
		div:has(> .list) {
			display: grid;
			grid-template: minmax(0, 1fr) / var(--ui-list-w) minmax(0, 1fr);
		}

		.open > .list,
		div:not(.open) > .detail {
			display: block;
		}

		.list {
			border-right: 1px solid var(--ui-border);
		}
	}
</style>
