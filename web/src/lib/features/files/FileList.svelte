<script lang="ts">
	import { useI18n } from '#lib/i18n/index.ts';
	import Card from '#lib/ui/blocks/Card.svelte';
	import FileRow from '#lib/ui/blocks/FileRow.svelte';
	import IconButton from '#lib/ui/primitives/IconButton.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';
	import type { RecordFiles } from './recordFiles.svelte.ts';
	import { sizeText } from './size.ts';

	let { files }: { files: RecordFiles } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.files);
	const kind = (type: string) => (type.startsWith('image/') ? 'picture' : 'other');
	const failed = $derived(files.task.refused?.key ?? files.refused);
	const reason = $derived(
		failed === 'file_too_large' ? words.tooLarge(Math.floor(files.largest / 1024 / 1024)) : failed ? i18n.reason(failed) : null,
	);
</script>

{#if files.list.length}
	<Card title={words.files}>
		{#each files.list as { id, stored, upload } (id)}
			{#if upload}
				<FileRow
					name={upload.file.name}
					detail={upload.problem ? i18n.reason(upload.problem) : upload.percent === null ? words.waiting : words.sending(upload.percent)}
					tone={upload.problem ? 'danger' : 'neutral'}
					kind={kind(upload.file.type)}
					picture={upload.picture ?? undefined}
				>
					{#snippet actions()}
						{#if upload.problem}<IconButton icon="retry" label={words.retry(upload.file.name)} onclick={() => files.retry(id)} />{/if}
						<IconButton icon="close" label={words.remove(upload.file.name)} onclick={() => files.remove(id)} />
					{/snippet}
				</FileRow>
			{:else if stored}
				{const address = $derived(`/files/${stored.workspaceId}/${id}`)}
				<FileRow
					name={stored.name}
					detail={stored.ready ? sizeText(stored.size, i18n.language) : words.coming}
					kind={kind(stored.type)}
					picture={stored.hasPreview ? `${address}?preview` : undefined}
					href={stored.ready ? address : undefined}
				>
					{#snippet actions()}
						<IconButton icon="close" label={words.remove(stored.name)} onclick={() => files.remove(id)} />
					{/snippet}
				</FileRow>
			{/if}
		{/each}
	</Card>
{/if}

{#if reason}
	{#key reason}
		<Toast
			text={reason}
			ongone={() => {
				files.refused = null;
				files.task.forget();
			}}
		/>
	{/key}
{:else if files.removed}
	{const removed = $derived(files.removed)}
	{#key removed}
		<Toast text={words.removed} action={words.undo} onaction={() => files.undoRemove(removed.id)} ongone={() => (files.removed = null)} />
	{/key}
{/if}
