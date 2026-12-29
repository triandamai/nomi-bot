<script lang="ts">
	import { useI18n } from '#lib/i18n/index.ts';
	import IconButton from '#lib/ui/primitives/IconButton.svelte';

	/** Lets someone choose files. */
	let { onchoose }: { onchoose: (files: File[]) => void } = $props();
	const i18n = useI18n();
	let input: HTMLInputElement;
</script>

<IconButton icon="paperclip" label={i18n.words.files.attach} onclick={() => input.click()} />
<input
	bind:this={input}
	type="file"
	multiple
	hidden
	aria-label={i18n.words.files.attach}
	onchange={() => {
		const files = [...(input.files ?? [])];
		// So that choosing the same one again counts as well.
		input.value = '';
		onchoose(files);
	}}
/>
