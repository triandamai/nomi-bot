<script lang="ts">
	import Icon from './Icon.svelte';
</script>

<span><Icon name="loader" /></span>

<style>
	span {
		animation: turn 800ms linear infinite;
	}

	@keyframes turn {
		to {
			rotate: 360deg;
		}
	}
</style>
