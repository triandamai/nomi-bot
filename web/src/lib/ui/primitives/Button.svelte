<script lang="ts">
	import type { IconName } from '../icons.ts';
	import { ready } from '../ready.svelte.ts';
	import Icon from './Icon.svelte';
	import Spinner from './Spinner.svelte';

	type Props = {
		text: string;
		variant?: 'primary' | 'secondary' | 'quiet' | 'danger';
		icon?: IconName;
		/** `submit` sends the form it is in. */
		type?: 'button' | 'submit';
		/** Makes it a link that looks like a button. */
		href?: string;
		enabled?: boolean;
		/** Something is happening. The button keeps its size and can't be pressed. */
		busy?: boolean;
		onclick?: () => void;
		/** Only for its place, never for its look. */
		class?: string;
	};
	let { text, variant = 'primary', icon, type = 'button', href, enabled = true, busy = false, onclick, class: place = '' }: Props = $props();
</script>

{#snippet inside()}
	{#if busy}<span class="busy"><Spinner /></span>{/if}
	<span class={['label', { hidden: busy }]}>
		{#if icon}<Icon name={icon} />{/if}
		<span>{text}</span>
	</span>
{/snippet}

{#if href}
	<a {href} class={['button', variant, place]} {onclick}>{@render inside()}</a>
{:else}
	<button {type} class={['button', variant, { off: !enabled }, place]} disabled={!enabled || busy || !ready.now} aria-busy={busy} {onclick}>{@render inside()}</button>
{/if}

<style>
	.button {
		position: relative;
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-height: 36px;
		padding: 4px 16px;
		border: 1px solid transparent;
		border-radius: var(--ui-r-sm);
		font-weight: var(--ui-weight-medium);
		text-align: center;
		user-select: none;
		transition:
			background-color var(--ui-dur-fast) ease,
			opacity var(--ui-dur-fast) ease,
			scale var(--ui-dur-fast) var(--ui-ease-out);
	}

	.label {
		display: inline-flex;
		align-items: center;
		gap: 8px;
	}

	.hidden {
		opacity: 0;
	}

	.busy {
		position: absolute;
	}

	.primary {
		background: var(--ui-accent);
		color: var(--ui-accent-ink);
	}

	.secondary {
		border-color: var(--ui-border-strong);
		background: var(--ui-surface);
	}

	.quiet {
		color: var(--ui-text-2);
	}

	.danger {
		border-color: var(--ui-border-strong);
		background: var(--ui-surface);
		color: var(--ui-danger);
	}

	.button:active:not(:disabled) {
		scale: 0.97;
	}

	.button:disabled {
		cursor: default;
	}

	.off:not([aria-busy='true']) {
		opacity: 0.4;
	}

	@media (hover: hover) and (pointer: fine) {
		.primary:hover:not(:disabled) {
			background: color-mix(in oklab, var(--ui-accent) 90%, transparent);
		}

		.secondary:hover:not(:disabled),
		.quiet:hover:not(:disabled) {
			background: var(--ui-surface-hover);
		}

		.danger:hover:not(:disabled) {
			background: var(--ui-danger-soft);
		}
	}

	@media (pointer: coarse), (max-width: 440px) {
		.button {
			min-height: var(--ui-touch);
		}
	}
</style>
