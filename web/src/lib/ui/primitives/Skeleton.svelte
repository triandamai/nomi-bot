<script lang="ts">
	/** Holds the place of something that is loading. Sizes are in pixels; without a width it fills the line. */
	let { height, width }: { height: number; width?: number } = $props();
</script>

<div aria-hidden="true" style:height="{height}px" style:max-width={width ? `${width}px` : undefined}></div>

<style>
	div {
		width: 100%;
		border-radius: var(--ui-r-sm);
		background: var(--ui-surface-2);
		animation: breathe 1600ms linear infinite alternate;
	}

	@keyframes breathe {
		to {
			opacity: 0.5;
		}
	}
</style>
