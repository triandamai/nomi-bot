<script lang="ts">
	import type { Snippet } from 'svelte';
	import Icon from '../primitives/Icon.svelte';

	type Props = {
		name: string;
		detail: string;
		tone?: 'neutral' | 'danger';
		/** Decides the icon while there is no picture. */
		kind?: 'picture' | 'other';
		/** The address of a small picture. */
		picture?: string;
		/** Opens it in a tab of its own. Without it, it is only read. */
		href?: string;
		actions?: Snippet;
	};
	/** A file in a card, with its buttons beside the link instead of inside it. */
	let { name, detail, tone = 'neutral', kind = 'other', picture, href, actions }: Props = $props();
	let broken = $state<string>();
</script>

{#snippet inside()}
	<span class="picture">
		{#if picture && picture !== broken}
			<img src={picture} alt="" width="40" height="40" onerror={() => (broken = picture)} />
		{:else}
			<Icon name={kind === 'picture' ? 'photo' : 'file'} size={20} />
		{/if}
	</span>
	<span class="text">
		<span class="name">{name}</span>
		<span class={['detail', tone]}>{detail}</span>
	</span>
{/snippet}

<div class="row">
	{#if href}
		<a {href} target="_blank" rel="noopener" data-sveltekit-preload-data="off">{@render inside()}</a>
	{:else}
		<div class="read">{@render inside()}</div>
	{/if}
	{#if actions}<div class="actions">{@render actions()}</div>{/if}
</div>

<style>
	.row {
		display: flex;
		align-items: center;
	}

	a,
	.read {
		display: flex;
		flex: 1;
		align-items: center;
		gap: 12px;
		min-width: 0;
		min-height: 56px;
		padding: 8px 16px;
	}

	a {
		outline-offset: -2px;
		transition: background-color var(--ui-dur-fast) ease;
	}

	a:active {
		background: var(--ui-surface-hover);
	}

	.picture {
		display: grid;
		flex: none;
		place-items: center;
		width: 40px;
		height: 40px;
		overflow: hidden;
		border-radius: var(--ui-r-sm);
		background: var(--ui-surface-2);
		color: var(--ui-text-2);
	}

	img {
		width: 40px;
		height: 40px;
		object-fit: cover;
	}

	.text {
		display: grid;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.name {
		display: -webkit-box;
		overflow: hidden;
		color: var(--ui-text);
		font-weight: var(--ui-weight-medium);
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
	}

	.detail {
		color: var(--ui-text-2);
		font-size: var(--ui-text-sm);
	}

	.danger {
		color: var(--ui-danger);
	}

	.actions {
		display: flex;
		flex: none;
		padding-inline-end: 8px;
	}

	@media (hover: hover) and (pointer: fine) {
		a:hover {
			background: var(--ui-surface-hover);
		}
	}
</style>
