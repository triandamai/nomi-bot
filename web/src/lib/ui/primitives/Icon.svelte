<script lang="ts">
	import { icons, type IconName } from '../icons.ts';

	let { name, size = 16 }: { name: IconName; size?: 16 | 20 | 24 } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
	{#each icons[name] as path (path)}<path d={path} />{/each}
</svg>

<style>
	svg {
		display: block;
		flex: none;
	}
</style>
