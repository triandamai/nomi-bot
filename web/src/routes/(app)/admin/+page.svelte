<script lang="ts">
	import AdminConsole from '#lib/features/admin/AdminConsole.svelte';

	let { data } = $props();
</script>

<AdminConsole me={data.me} />
