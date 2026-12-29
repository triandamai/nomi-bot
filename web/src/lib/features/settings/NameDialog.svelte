<script lang="ts">
	import { untrack } from 'svelte';
	import type { Task } from '#lib/api/task.svelte.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Field from '#lib/ui/primitives/Field.svelte';
	import Dialog from '#lib/ui/shells/Dialog.svelte';

	type Props = {
		title: string;
		label: string;
		button: string;
		start?: string;
		task: Task<string>;
		onclose: () => void;
		onsave: (name: string) => void;
	};
	let { title, label, button, start = '', task, onclose, onsave }: Props = $props();
	const i18n = useI18n();
	let name = $state(untrack(() => start));
</script>

<Dialog {title} {onclose} onsubmit={() => onsave(name)}>
	<Field {label} bind:value={name} error={task.refused ? i18n.reason(task.refused.key) : undefined} />
	{#snippet actions()}
		<Button text={i18n.words.ui.cancel} variant="secondary" onclick={onclose} />
		<Button text={button} type="submit" busy={task.busy !== null} />
	{/snippet}
</Dialog>
