<script lang="ts">
	import { uiWords } from '../words.ts';
	import IconButton from './IconButton.svelte';

	type Props = {
		label: string;
		value: string;
		kind?: 'text' | 'email' | 'name' | 'code' | 'password' | 'new-password';
		hint?: string;
		/** What is wrong and how to fix it. Keyboard focus moves here when it appears. */
		error?: string;
	};
	let { label, value = $bindable(), kind = 'text', hint, error }: Props = $props();

	const words = uiWords();
	const id = $props.id();
	let input: HTMLInputElement;
	let shown = $state(false);
	const secret = $derived(kind === 'password' || kind === 'new-password');
	const how = $derived(
		{
			text: { autocomplete: 'off' },
			email: { autocomplete: 'email', inputmode: 'email', autocapitalize: 'none', spellcheck: false },
			name: { autocomplete: 'name' },
			code: { autocomplete: 'one-time-code', inputmode: 'numeric', maxlength: 6 },
			password: { autocomplete: 'current-password' },
			'new-password': { autocomplete: 'new-password' },
		}[kind] as Partial<Record<string, string>>,
	);

	$effect(() => {
		if (error) input.focus();
	});
</script>

<div class="field">
	<label for={id}>{label}</label>
	<div class={['box', { wrong: error }]}>
		<input
			{id}
			bind:this={input}
			bind:value
			name={kind}
			type={secret && !shown ? 'password' : 'text'}
			aria-invalid={error ? true : undefined}
			aria-describedby={error || hint ? `${id}-below` : undefined}
			{...how}
		/>
		{#if secret}
			<IconButton
				icon={shown ? 'hide' : 'show'}
				label={shown ? words.hidePassword : words.showPassword}
				onclick={() => (shown = !shown)}
			/>
		{/if}
	</div>
	{#if error || hint}<p id="{id}-below" class={{ error }} aria-live="polite">{error ?? hint}</p>{/if}
</div>

<style>
	.field {
		display: grid;
		gap: 8px;
	}

	label {
		color: var(--ui-text-2);
		font-size: var(--ui-text-sm);
		font-weight: var(--ui-weight-medium);
	}

	.box {
		display: flex;
		align-items: center;
		min-height: 40px;
		border-radius: var(--ui-r-sm);
		background: var(--ui-surface);
		box-shadow: inset 0 0 0 1px var(--ui-input-border);
	}

	.box:focus-within {
		box-shadow: inset 0 0 0 2px var(--ui-accent);
	}

	.wrong,
	.wrong:focus-within {
		box-shadow: inset 0 0 0 2px var(--ui-danger);
	}

	input {
		flex: 1;
		min-width: 0;
		align-self: stretch;
		padding: 8px 12px;
		border: 0;
		/* Focus shows around the box. High contrast only draws outlines. */
		outline: 2px solid transparent;
		background: none;
	}

	p {
		color: var(--ui-text-3);
		font-size: var(--ui-text-sm);
	}

	.error {
		color: var(--ui-danger);
	}

	@media (pointer: coarse), (max-width: 440px) {
		.box {
			min-height: 48px;
		}

		input {
			font-size: var(--ui-text-input-touch);
		}
	}
</style>
