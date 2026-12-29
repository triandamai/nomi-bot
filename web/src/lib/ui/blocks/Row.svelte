<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { IconName } from '../icons.ts';
	import Icon from '../primitives/Icon.svelte';
	import { ready } from '../ready.svelte.ts';

	type Props = {
		title: string;
		detail?: string;
		icon?: IconName;
		chosen?: boolean;
		/** Opens a page, or does something. Without either it is only read. */
		href?: string;
		onclick?: () => void;
		end?: Snippet;
	};
	let { title, detail, icon, chosen = false, href, onclick, end }: Props = $props();
</script>

{#snippet inside()}
	{#if icon}<Icon name={icon} size={20} />{/if}
	<span class="text">
		<span class="title">{title}</span>
		{#if detail}<span class="detail">{detail}</span>{/if}
	</span>
	{@render end?.()}
{/snippet}

{#if href}
	<a {href} class={['row press', { chosen }]} aria-current={chosen ? 'page' : undefined}>{@render inside()}</a>
{:else if onclick}
	<button type="button" class={['row press', { chosen }]} aria-pressed={chosen ? true : undefined} disabled={!ready.now} {onclick}>
		{@render inside()}
	</button>
{:else}
	<div class="row">{@render inside()}</div>
{/if}

<style>
	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		width: 100%;
		min-height: 56px;
		padding: 8px 16px;
		color: var(--ui-text-2);
		text-align: start;
	}

	.press {
		outline-offset: -2px;
		transition: background-color var(--ui-dur-fast) ease;
	}

	.press:active {
		background: var(--ui-surface-hover);
	}

	.text {
		flex: 1;
		display: grid;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.title,
	.detail {
		display: -webkit-box;
		overflow: hidden;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
	}

	.title {
		color: var(--ui-text);
		font-weight: var(--ui-weight-medium);
	}

	.detail {
		font-size: var(--ui-text-sm);
	}

	@media (hover: hover) and (pointer: fine) {
		.press:hover {
			background: var(--ui-surface-hover);
		}
	}

	.chosen,
	.chosen:hover {
		background: var(--ui-accent-soft);
	}
</style>
