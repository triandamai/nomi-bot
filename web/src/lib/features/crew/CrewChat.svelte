<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { useLive } from '#lib/api/context.ts';
	import { refresh } from '#lib/api/refresh.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import AddFiles from '#lib/features/files/AddFiles.svelte';
	import FileList from '#lib/features/files/FileList.svelte';
	import { RecordFiles, type LoadedFiles } from '#lib/features/files/recordFiles.svelte.ts';
	import { useUploads } from '#lib/features/files/uploads.svelte.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import { newId } from '#lib/id.ts';
	import Actions from '#lib/ui/blocks/Actions.svelte';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Field from '#lib/ui/primitives/Field.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';
	import type { ApprovalRequest } from '$proto/approvals_pb.ts';
	import type { ChatMessage } from '$proto/messages_pb.ts';

	let {
		workspaceId,
		conversationId,
		title,
		messages,
		approvals,
		loadedFiles,
		problem,
	}: {
		workspaceId: string;
		conversationId: string;
		title: string;
		messages: ChatMessage[];
		approvals: ApprovalRequest[];
		loadedFiles: LoadedFiles | null;
		problem: string | null;
	} = $props();

	const i18n = useI18n();
	const words = $derived(i18n.words.crew);
	const uploads = useUploads();
	const live = useLive();
	const task = new Task<string>();

	const files = untrack(() => new RecordFiles({ workspaceId, feature: 'messages', id: conversationId }, loadedFiles, uploads));

	onMount(() =>
		live.listen(() => {
			if (loadedFiles) void files.refresh();
		}),
	);

	let messageText = $state('');

	const send = () =>
		task.run('send', async () => {
			const text = messageText.trim();
			if (!text) return;
			await api.messages.create({
				id: newId(),
				workspaceId,
				conversationId,
				threadId: 'main',
				role: 'user',
				senderName: 'You',
				text,
				dispatch: true,
			});
			messageText = '';
			await refresh('live:changes');
		});

	const stop = () =>
		task.run('stop', async () => {
			await api.messages.stop({
				workspaceId,
				conversationId,
				threadId: 'main',
			});
			await refresh('live:changes');
		});

	const resolve = (item: ApprovalRequest, allow: boolean) =>
		task.run(item.id, async () => {
			await api.approvals.resolve({
				id: item.id,
				baseVersion: item.version,
				decision: allow ? 'approved' : 'denied',
			});
			await refresh('live:changes');
		});
</script>

<Screen title={title || words.crew} back="/crew" backOn="narrow">
	{#snippet actions()}
		{#if files.canAdd}<AddFiles onchoose={(picked) => files.add(picked)} />{/if}
	{/snippet}
	<Page gap={16}>
		{#if problem}
			<Notice text={i18n.reason(problem)} tone="danger" />
		{/if}
		{#if approvals.length > 0}
			<Card title={words.approvals}>
				{#each approvals as item (item.id)}
					<div class="approval">
						<Row title={item.toolName} detail={item.summary} icon="alert">
							{#snippet end()}<Badge text="pending" tone="warn" />{/snippet}
						</Row>
						<div class="pad">
							<Actions>
								<Button text={words.allow} busy={task.busy === item.id} onclick={() => resolve(item, true)} />
								<Button text={words.deny} variant="secondary" busy={task.busy === item.id} onclick={() => resolve(item, false)} />
							</Actions>
						</div>
					</div>
				{/each}
			</Card>
		{/if}
		{#if messages.length === 0}
			<Card>
				<Row title={words.threadEmpty} icon="notes" />
			</Card>
		{:else}
			<Card>
				{#each messages as message (message.id)}
					<Row title={message.senderName || message.role} detail={message.text}>
						{#snippet end()}
							{#if message.role === 'assistant'}<Badge text="AI" tone="accent" />{/if}
						{/snippet}
					</Row>
				{/each}
			</Card>
		{/if}
		<Card>
			<form
				class="composer"
				onsubmit={(event) => {
					event.preventDefault();
					void send();
				}}
			>
				<Field label={words.message} bind:value={messageText} />
				<Actions>
					<Button text={words.send} type="submit" busy={task.busy === 'send'} />
					<Button text={words.stop} variant="secondary" busy={task.busy === 'stop'} onclick={stop} />
				</Actions>
			</form>
		</Card>
		<FileList {files} />
	</Page>
</Screen>

{#if task.refused}
	{#key task.refused}<Toast text={i18n.reason(task.refused.key)} ongone={() => task.forget()} />{/key}
{/if}

<style>
	.pad {
		padding: 12px 16px;
	}

	.approval {
		display: grid;
	}

	.composer {
		display: grid;
		gap: 12px;
		padding: 16px;
	}
</style>
