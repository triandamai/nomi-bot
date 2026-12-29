<script lang="ts">
	import type { IconName } from '../icons.ts';
	import { ready } from '../ready.svelte.ts';
	import Icon from './Icon.svelte';

	type Props = {
		icon: IconName;
		/** What it does, for screen readers and as a tip. */
		label: string;
		/** Leave it out for a button that isn't a switch. */
		pressed?: boolean;
		href?: string;
		enabled?: boolean;
		onclick?: () => void;
		class?: string;
	};
	let { icon, label, pressed, href, enabled = true, onclick, class: place = '' }: Props = $props();
</script>

{#if href}
	<a {href} class={['icon-button', place]} aria-label={label} title={label} {onclick}><Icon name={icon} size={20} /></a>
{:else}
	<button
		type="button"
		class={['icon-button', { off: !enabled }, place]}
		aria-label={label}
		title={label}
		aria-pressed={pressed}
		disabled={!enabled || !ready.now}
		{onclick}
	>
		<Icon name={icon} size={20} />
	</button>
{/if}

<style>
	.icon-button {
		display: inline-flex;
		flex: none;
		align-items: center;
		justify-content: center;
		width: 36px;
		height: 36px;
		border-radius: var(--ui-r-sm);
		color: var(--ui-text-2);
		transition:
			background-color var(--ui-dur-fast) ease,
			color var(--ui-dur-fast) ease,
			scale var(--ui-dur-fast) var(--ui-ease-out);
	}

	.icon-button[aria-pressed='true'] {
		background: var(--ui-accent-soft);
		color: var(--ui-accent-text);
	}

	.icon-button:active:not(:disabled) {
		scale: 0.97;
	}

	.icon-button:disabled {
		cursor: default;
	}

	.off {
		opacity: 0.4;
	}

	@media (hover: hover) and (pointer: fine) {
		.icon-button:hover:not(:disabled, [aria-pressed='true']) {
			background: var(--ui-surface-hover);
			color: var(--ui-text);
		}
	}

	@media (pointer: coarse), (max-width: 440px) {
		.icon-button {
			width: var(--ui-touch);
			height: var(--ui-touch);
		}
	}
</style>
