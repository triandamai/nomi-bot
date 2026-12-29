<script lang="ts">
	import type { Snippet } from 'svelte';
	import IconButton from '../primitives/IconButton.svelte';
	import { uiWords } from '../words.ts';

	type Props = {
		title: string;
		/** `spoken` is only for screen readers, where the content starts with its own title. */
		titled?: 'shown' | 'spoken';
		/** Where back goes. */
		back?: string;
		/** `narrow` leaves back out where the list is beside it. */
		backOn?: 'always' | 'narrow';
		actions?: Snippet;
		children: Snippet;
	};
	/** A bar with a title, and content below it that scrolls. */
	let { title, titled = 'shown', back, backOn = 'always', actions, children }: Props = $props();
	const words = uiWords();
</script>

<section class="screen" aria-label={title}>
	<header class={{ 'with-back': back }}>
		{#if back}<IconButton icon="back" label={words.back} href={back} class="screen-back {backOn}" />{/if}
		<h1><span class={titled}>{title}</span></h1>
		{@render actions?.()}
	</header>
	<div class="content">{@render children()}</div>
</section>

<style>
	.screen {
		display: grid;
		grid-template: auto minmax(0, 1fr) / minmax(0, 1fr);
		height: 100%;
	}

	header {
		display: flex;
		align-items: center;
		gap: 4px;
		min-height: calc(var(--ui-topbar-h) + 1px);
		padding: 0 8px 0 16px;
		border-bottom: 1px solid var(--ui-border);
	}

	.with-back {
		padding-left: 4px;
	}

	h1 {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		font-size: var(--ui-text-lg);
		line-height: 1.3;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.spoken {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
	}

	.content {
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	@media (min-width: 840px) {
		header :global(.screen-back.narrow) {
			display: none;
		}
	}
</style>
