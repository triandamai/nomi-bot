<script lang="ts">
	import Icon from './Icon.svelte';

	let { label, value = $bindable(), oninput }: { label: string; value: string; oninput?: () => void } = $props();
</script>

<label>
	<Icon name="search" />
	<input type="search" bind:value {oninput} aria-label={label} placeholder={label} autocomplete="off" />
</label>

<style>
	label {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 36px;
		padding-left: 12px;
		border-radius: var(--ui-r-sm);
		background: var(--ui-surface);
		box-shadow: inset 0 0 0 1px var(--ui-input-border);
		color: var(--ui-text-3);
	}

	label:focus-within {
		box-shadow: inset 0 0 0 2px var(--ui-accent);
	}

	input {
		flex: 1;
		min-width: 0;
		align-self: stretch;
		padding: 4px 12px 4px 0;
		border: 0;
		/* Focus shows around the box. High contrast only draws outlines. */
		outline: 2px solid transparent;
		background: none;
		color: var(--ui-text);
		appearance: none;
	}

	input::placeholder {
		color: var(--ui-text-3);
		opacity: 1;
	}

	@media (pointer: coarse), (max-width: 440px) {
		label {
			min-height: var(--ui-touch);
		}

		input {
			font-size: var(--ui-text-input-touch);
		}
	}
</style>
