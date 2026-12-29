<script lang="ts">
	import { refresh } from '#lib/api/refresh.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import { APP_NAME } from '#lib/app.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Actions from '#lib/ui/blocks/Actions.svelte';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';
	import type { ApprovalRequest } from '$proto/approvals_pb.ts';

	let { data } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.dashboard);
	const task = new Task<string>();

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

<svelte:head><title>{words.title} – {APP_NAME}</title></svelte:head>

<Screen title={words.title}>
	<Page gap={16}>
		{#if data.problem}
			<Notice text={i18n.reason(data.problem)} tone="danger" />
		{/if}
		<Card>
			<Row title={words.projects} icon="folder" href="/projects">
				{#snippet end()}<Badge text={String(data.projectCount)} />{/snippet}
			</Row>
			<Row title={words.crew} icon="users" href="/crew">
				{#snippet end()}<Badge text={String(data.crewCount)} />{/snippet}
			</Row>
		</Card>
		{#if data.approvals.length === 0}
			<Card title={words.emptyTitle}>
				<Row title={words.emptyText} icon="check" />
				<div class="pad">
					<Actions>
						<Button text={words.openProjects} href="/projects" />
						<Button text={words.openCrew} href="/crew" variant="secondary" />
					</Actions>
				</div>
			</Card>
		{:else}
			<Card title={words.approvals}>
				{#each data.approvals as item (item.id)}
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
</style>
