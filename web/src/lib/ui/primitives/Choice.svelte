<script lang="ts" generics="T extends string | number">
	import { ready } from '../ready.svelte.ts';

	type Props = { label: string; options: { value: T; text: string }[]; value: T; onchange?: (value: T) => void };
	/** One of a few, all in view. */
	let { label, options, value, onchange }: Props = $props();
	const name = $props.id();
</script>

<div role="radiogroup" aria-label={label}>
	{#each options as option (option.value)}
		<label>
			<input type="radio" {name} disabled={!ready.now} checked={option.value === value} onchange={() => onchange?.(option.value)} />
			<span>{option.text}</span>
		</label>
	{/each}
</div>

<style>
	div {
		display: grid;
		grid-auto-columns: minmax(0, 1fr);
		grid-auto-flow: column;
		padding: 4px;
		border-radius: var(--ui-r-md);
		background: var(--ui-surface-2);
	}

	label {
		position: relative;
		display: flex;
		cursor: pointer;
	}

	input {
		position: absolute;
		inset: 0;
		opacity: 0;
		cursor: pointer;
	}

	span {
		flex: 1;
		display: grid;
		place-items: center;
		min-height: 32px;
		padding: 4px 8px;
		border: 1px solid transparent;
		border-radius: var(--ui-r-sm);
		color: var(--ui-text-2);
		font-weight: var(--ui-weight-medium);
		text-align: center;
		transition:
			background-color var(--ui-dur-fast) ease,
			color var(--ui-dur-fast) ease;
	}

	input:checked + span {
		border-color: var(--ui-border);
		background: var(--ui-surface);
		color: var(--ui-text);
	}

	input:focus-visible + span {
		outline: 2px solid var(--ui-accent);
		outline-offset: 1px;
	}

	@media (pointer: coarse), (max-width: 440px) {
		span {
			min-height: var(--ui-touch);
		}
	}
</style>
