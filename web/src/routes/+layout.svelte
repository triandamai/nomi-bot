<script lang="ts">
	import '../app.css';
	import { onMount } from 'svelte';
	import { languages, reason, setI18n } from '#lib/i18n/index.ts';
	import { ready } from '#lib/ui/ready.svelte.ts';
	import { setUiWords } from '#lib/ui/words.ts';

	let { data, children } = $props();
	const words = $derived(languages[data.language]);

	setI18n({
		get language() {
			return data.language;
		},
		get words() {
			return words;
		},
		reason: (key) => reason(words, key),
	});
	setUiWords({
		get back() {
			return words.ui.back;
		},
		get close() {
			return words.ui.close;
		},
		get showPassword() {
			return words.ui.showPassword;
		},
		get hidePassword() {
			return words.ui.hidePassword;
		},
	});

	onMount(() => {
		ready.now = true;
	});

	$effect(() => {
		document.documentElement.lang = data.language;
		document.documentElement.dataset.theme = data.theme;
	});
</script>

{@render children()}
