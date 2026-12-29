<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { IconName } from '../icons.ts';
	import Icon from '../primitives/Icon.svelte';

	/** For a screen without anything to show: nothing yet, nothing found, or something went wrong. */
	type Props = { icon: IconName; title: string; heading?: 'h1' | 'h2'; text?: string; action?: Snippet };
	let { icon, title, heading = 'h2', text, action }: Props = $props();
</script>

<div class="empty">
	<span class="picture"><Icon name={icon} size={20} /></span>
	<div class="words">
		<svelte:element this={heading}>{title}</svelte:element>
		{#if text}<p>{text}</p>{/if}
	</div>
	{@render action?.()}
</div>

<style>
	.empty {
		display: grid;
		justify-items: center;
		gap: 16px;
		padding: 48px 24px;
		text-align: center;
	}

	.picture {
		display: grid;
		place-items: center;
		width: 48px;
		height: 48px;
		border-radius: var(--ui-r-md);
		background: var(--ui-surface-2);
		color: var(--ui-text-2);
	}

	.words {
		display: grid;
		gap: 4px;
		max-width: 320px;
	}

	p {
		color: var(--ui-text-2);
	}
</style>
