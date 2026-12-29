<script lang="ts">
	import type { Task } from '#lib/api/task.svelte.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Dialog from '#lib/ui/shells/Dialog.svelte';

	type Props = { title: string; text: string; button: string; task: Task<string>; onclose: () => void; onyes: () => void };
	let { title, text, button, task, onclose, onyes }: Props = $props();
	const i18n = useI18n();
</script>

<Dialog {title} {onclose}>
	<p>{text}</p>
	{#if task.refused}<Notice text={i18n.reason(task.refused.key)} />{/if}
	{#snippet actions()}
		<Button text={i18n.words.ui.cancel} variant="secondary" onclick={onclose} />
		<Button text={button} variant="danger" busy={task.busy !== null} onclick={onyes} />
	{/snippet}
</Dialog>

<style>
	p {
		color: var(--ui-text-2);
	}
</style>
