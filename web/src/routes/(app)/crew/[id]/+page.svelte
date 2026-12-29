<script lang="ts">
	import CrewChat from '#lib/features/crew/CrewChat.svelte';

	let { data } = $props();
</script>

{#key data.conversationId}
	<CrewChat
		workspaceId={data.workspaceId}
		conversationId={data.conversationId}
		title={data.title}
		messages={data.messages}
		approvals={data.approvals}
		loadedFiles={data.files}
		problem={data.problem}
	/>
{/key}
