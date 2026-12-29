<script lang="ts">
	import { untrack } from 'svelte';
	import type { Task } from '#lib/api/task.svelte.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Choice from '#lib/ui/primitives/Choice.svelte';
	import Dialog from '#lib/ui/shells/Dialog.svelte';
	import type { Member, Role } from '$proto/workspaces_pb.ts';
	import { roleHelp, roleName, rolesToGive } from './roles.ts';

	type Props = {
		member: Member;
		mine: Role;
		task: Task<string>;
		onclose: () => void;
		onremove: () => void;
		onsave: (role: Role) => void;
	};
	let { member, mine, task, onclose, onremove, onsave }: Props = $props();
	const i18n = useI18n();
	let role = $state(untrack(() => member.role));
</script>

<Dialog title={member.name} {onclose} onsubmit={() => onsave(role)}>
	<Choice
		label={member.name}
		options={rolesToGive(mine).map((value) => ({ value, text: roleName(i18n.words, value) }))}
		value={role}
		onchange={(value) => (role = value)}
	/>
	<p>{roleHelp(i18n.words, role)}</p>
	{#if task.refused}<Notice text={i18n.reason(task.refused.key)} />{/if}
	{#snippet actions()}
		<Button text={i18n.words.settings.removeShort} variant="secondary" onclick={onremove} />
		<Button text={i18n.words.settings.save} type="submit" busy={task.busy !== null} />
	{/snippet}
</Dialog>

<style>
	p {
		color: var(--ui-text-2);
	}
</style>
