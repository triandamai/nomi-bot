<script lang="ts">
	import { fly } from 'svelte/transition';
	import Button from '../primitives/Button.svelte';

	type Props = { text: string; action?: string; onaction?: () => void; ongone: () => void };
	/** Something that just happened, with a few seconds to undo it. */
	let { text, action, onaction, ongone }: Props = $props();

	$effect(() => {
		const timer = setTimeout(ongone, action ? 8_000 : 4_000);
		return () => clearTimeout(timer);
	});
</script>

<div class="toast" role="status" transition:fly={{ y: 16, duration: 180 }}>
	<span>{text}</span>
	{#if action}
		<Button
			text={action}
			variant="quiet"
			onclick={() => {
				onaction?.();
				ongone();
			}}
		/>
	{/if}
</div>

<style>
	.toast {
		position: fixed;
		inset: auto 16px calc(72px + env(safe-area-inset-bottom)) 16px;
		z-index: 1;
		display: flex;
		align-items: center;
		gap: 16px;
		width: fit-content;
		min-height: 56px;
		max-width: 440px;
		margin: 0 auto;
		padding: 8px 8px 8px 16px;
		border: 1px solid var(--ui-border-strong);
		border-radius: var(--ui-r-md);
		background: var(--ui-elevated);
		box-shadow: 0 8px 24px var(--ui-shadow);
	}

	@media (min-width: 840px) {
		.toast {
			bottom: 16px;
		}
	}
</style>
