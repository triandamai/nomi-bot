<script lang="ts">
	let { text, tone = 'neutral' }: { text: string; tone?: 'neutral' | 'accent' | 'warn' | 'danger' } = $props();
</script>

<span class={tone}>{text}</span>

<style>
	span {
		flex: none;
		padding: 4px 8px;
		border-radius: var(--ui-r-pill);
		background: var(--ui-surface-2);
		color: var(--ui-text-2);
		font-size: var(--ui-text-sm);
		line-height: 1.2;
		white-space: nowrap;
	}

	.accent {
		background: var(--ui-accent-soft);
		color: var(--ui-accent-text);
	}

	.warn {
		background: var(--ui-warn-soft);
		color: var(--ui-warn);
	}

	.danger {
		background: var(--ui-danger-soft);
		color: var(--ui-danger);
	}
</style>
