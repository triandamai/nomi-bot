<script lang="ts">
	import type { Task } from '#lib/api/task.svelte.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Choice from '#lib/ui/primitives/Choice.svelte';
	import Field from '#lib/ui/primitives/Field.svelte';
	import Dialog from '#lib/ui/shells/Dialog.svelte';
	import { Role } from '$proto/workspaces_pb.ts';
	import { roleName } from './roles.ts';

	let { task, onclose, onsend }: { task: Task<string>; onclose: () => void; onsend: (email: string, role: Role) => void } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.settings);
	let email = $state('');
	let role = $state(Role.MEMBER);
</script>

<Dialog title={words.invite} {onclose} onsubmit={() => onsend(email, role)}>
	<p>{words.inviteText}</p>
	<Field label={words.email} kind="email" bind:value={email} error={task.refused ? i18n.reason(task.refused.key) : undefined} />
	<Choice
		label={words.members}
		options={[Role.MEMBER, Role.ADMIN].map((value) => ({ value, text: roleName(i18n.words, value) }))}
		value={role}
		onchange={(value) => (role = value)}
	/>
	{#snippet actions()}
		<Button text={i18n.words.ui.cancel} variant="secondary" onclick={onclose} />
		<Button text={words.sendInvite} type="submit" busy={task.busy !== null} />
	{/snippet}
</Dialog>

<style>
	p {
		color: var(--ui-text-2);
	}
</style>
