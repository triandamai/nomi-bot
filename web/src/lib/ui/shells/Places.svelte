<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { IconName } from '../icons.ts';
	import Icon from '../primitives/Icon.svelte';

	type Props = {
		label: string;
		places: { href: string; text: string; icon: IconName; chosen: boolean }[];
		/** `hidden` while a phone shows a detail. */
		bar?: 'shown' | 'hidden';
		children: Snippet;
	};
	/** The main places: a bar below on a phone, a rail beside on a wide screen. */
	let { label, places, bar = 'shown', children }: Props = $props();
</script>

<div class="places">
	<nav aria-label={label} class={bar}>
		{#each places as place (place.href)}
			<a href={place.href} aria-current={place.chosen ? 'page' : undefined}>
				<Icon name={place.icon} size={20} />
				<span>{place.text}</span>
			</a>
		{/each}
	</nav>
	<main>{@render children()}</main>
</div>

<style>
	.places {
		position: fixed;
		inset: 0;
		display: grid;
		grid-template: minmax(0, 1fr) auto / minmax(0, 1fr);
		height: 100dvh;
		padding: env(safe-area-inset-top) env(safe-area-inset-right) 0 env(safe-area-inset-left);
	}

	main {
		grid-row: 1;
		min-width: 0;
	}

	nav {
		grid-row: 2;
		display: grid;
		grid-auto-columns: minmax(0, 1fr);
		grid-auto-flow: column;
		padding-bottom: env(safe-area-inset-bottom);
		border-top: 1px solid var(--ui-border);
		background: var(--ui-surface);
	}

	nav.hidden {
		display: none;
	}

	a {
		display: grid;
		align-content: center;
		justify-items: center;
		grid-template-columns: minmax(0, 1fr);
		gap: 4px;
		min-height: 56px;
		padding: 8px 4px;
		outline-offset: -4px;
		color: var(--ui-text-2);
		font-size: var(--ui-text-sm);
		font-weight: var(--ui-weight-medium);
	}

	span {
		overflow: hidden;
		max-width: 100%;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	a[aria-current] {
		color: var(--ui-accent-text);
	}

	@media (min-width: 840px) {
		.places {
			grid-template: minmax(0, 1fr) / var(--ui-rail-w) minmax(0, 1fr);
		}

		main {
			grid-column: 2;
		}

		nav,
		nav.hidden {
			grid-area: 1 / 1;
			display: flex;
			flex-direction: column;
			gap: 4px;
			padding: 12px;
			border-top: 0;
			border-right: 1px solid var(--ui-border);
		}

		a {
			display: flex;
			align-items: center;
			gap: 12px;
			min-height: 40px;
			padding: 8px 12px;
			border-radius: var(--ui-r-sm);
			font-size: var(--ui-text-md);
			transition: background-color var(--ui-dur-fast) ease;
		}

		a[aria-current] {
			background: var(--ui-surface-2);
			color: var(--ui-text);
		}
	}

	@media (min-width: 840px) and (hover: hover) and (pointer: fine) {
		a:hover:not([aria-current]) {
			background: var(--ui-surface-hover);
		}
	}
</style>
