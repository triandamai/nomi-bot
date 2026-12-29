<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { IconName } from '../icons.ts';
	import Icon from '../primitives/Icon.svelte';
	import Actions from './Actions.svelte';

	type Props = { text: string; tone?: 'neutral' | 'accent' | 'warn' | 'danger'; icon?: IconName; actions?: Snippet };
	/** Something to know about this screen. */
	let { text, tone = 'danger', icon = 'alert', actions }: Props = $props();
</script>

<div class={['notice', tone]} role="status">
	<p><Icon name={icon} /><span>{text}</span></p>
	{#if actions}<Actions>{@render actions()}</Actions>{/if}
</div>

<style>
	.notice {
		display: grid;
		gap: 12px;
		padding: 12px;
		border-radius: var(--ui-r-md);
	}

	p {
		display: flex;
		gap: 8px;
	}

	p > :global(svg) {
		margin-top: 2px;
	}

	span {
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.neutral {
		background: var(--ui-surface-2);
		color: var(--ui-text-2);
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
