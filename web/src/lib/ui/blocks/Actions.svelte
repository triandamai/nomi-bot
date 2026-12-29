<script lang="ts">
	import type { Snippet } from 'svelte';

	/** Buttons that belong together, secondary ones first and the main one last. */
	let { children }: { children: Snippet } = $props();
</script>

<div class="actions"><div class="row">{@render children()}</div></div>

<style>
	.actions {
		container-type: inline-size;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		gap: 8px;
	}

	/* Narrow: they share the width, and the main one of three gets its own line below. */
	@container (max-width: 440px) {
		.row > :global(*) {
			flex: 1 1 calc(50% - 4px);
			min-height: var(--ui-touch);
		}
	}
</style>
