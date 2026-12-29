<script lang="ts">
	import { ready } from '../ready.svelte.ts';

	type Props = { label: string; value: string; size?: 'title' | 'body'; oninput?: (text: string) => void };
	/** Text without a box, for writing. It grows with what is in it. */
	let { label, value, size = 'body', oninput }: Props = $props();
</script>

<textarea
	class={size}
	rows="1"
	{value}
	readonly={!ready.now}
	aria-label={label}
	placeholder={label}
	oninput={(event) => oninput?.(size === 'title' ? event.currentTarget.value.replaceAll('\n', ' ') : event.currentTarget.value)}
	onkeydown={(event) => {
		if (size === 'title' && event.key === 'Enter') event.preventDefault();
	}}
></textarea>

<style>
	textarea {
		display: block;
		width: 100%;
		border: 0;
		/* The cursor shows focus. High contrast draws this too. */
		outline: 2px solid transparent;
		background: none;
		resize: none;
		field-sizing: content;
	}

	textarea::placeholder {
		color: var(--ui-text-3);
		opacity: 1;
	}

	.title {
		font-size: var(--ui-text-lg);
		font-weight: var(--ui-weight-medium);
		line-height: 1.3;
	}

	.body {
		min-height: 200px;
	}

	@media (pointer: coarse), (max-width: 440px) {
		.body {
			font-size: var(--ui-text-input-touch);
		}
	}
</style>
