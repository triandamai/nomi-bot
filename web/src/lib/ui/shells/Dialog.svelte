<script lang="ts">
	import type { Snippet } from 'svelte';
	import Actions from '../blocks/Actions.svelte';
	import IconButton from '../primitives/IconButton.svelte';
	import { uiWords } from '../words.ts';

	type Props = {
		title: string;
		onclose: () => void;
		/** Pressing Enter in an input, or a `submit` button. */
		onsubmit?: () => void;
		actions?: Snippet;
		children: Snippet;
	};
	/** A question or a small task: a sheet from below on a phone, a dialog in the middle on a wide screen. */
	let { title, onclose, onsubmit, actions, children }: Props = $props();

	const words = uiWords();
	const id = $props.id();
	let dialog: HTMLDialogElement;
	$effect(() => dialog.showModal());
</script>

<dialog
	bind:this={dialog}
	aria-labelledby={id}
	{onclose}
	onclick={(event) => {
		if (event.target === dialog) dialog.close();
	}}
>
	<form
		novalidate
		onsubmit={(event) => {
			event.preventDefault();
			onsubmit?.();
		}}
	>
		<header>
			<h2 {id}>{title}</h2>
			<IconButton icon="close" label={words.close} onclick={() => dialog.close()} />
		</header>
		<div class="content">{@render children()}</div>
		{#if actions}<footer><Actions>{@render actions()}</Actions></footer>{/if}
	</form>
</dialog>

<style>
	dialog {
		width: 100%;
		max-width: 100%;
		max-height: calc(100dvh - 32px);
		margin: auto 0 0;
		border: 1px solid var(--ui-border);
		border-bottom: 0;
		border-radius: var(--ui-r-sheet) var(--ui-r-sheet) 0 0;
		background: var(--ui-elevated);
		color: var(--ui-text);
		box-shadow: 0 16px 48px var(--ui-shadow);
	}

	dialog[open] {
		display: flex;
		animation: rise var(--ui-dur-sheet) var(--ui-ease-drawer);
	}

	dialog::backdrop {
		background: var(--ui-scrim);
		animation: appear var(--ui-dur-base) ease;
	}

	form {
		flex: 1;
		display: grid;
		grid-template: auto minmax(0, 1fr) auto / minmax(0, 1fr);
		padding-bottom: env(safe-area-inset-bottom);
	}

	header {
		display: flex;
		align-items: center;
		min-height: 56px;
		padding: 8px 8px 8px 16px;
	}

	h2 {
		flex: 1;
		min-width: 0;
		font-size: var(--ui-text-lg);
		line-height: 1.3;
		overflow-wrap: anywhere;
	}

	.content {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 16px;
		padding: 0 16px 16px;
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	footer {
		padding: 16px;
		border-top: 1px solid var(--ui-border);
	}

	@media (min-width: 600px) {
		dialog {
			max-width: 440px;
			margin: auto;
			border-bottom: 1px solid var(--ui-border);
			border-radius: var(--ui-r-lg);
		}

		dialog[open] {
			animation: grow var(--ui-dur-base) var(--ui-ease-out);
		}
	}

	@keyframes rise {
		from {
			translate: 0 100%;
		}
	}

	@keyframes grow {
		from {
			scale: 0.96;
			opacity: 0;
		}
	}

	@keyframes appear {
		from {
			opacity: 0;
		}
	}
</style>
