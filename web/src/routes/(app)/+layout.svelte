<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { countPages, refresh } from '#lib/api/refresh.ts';
	import type { Live } from '#lib/api/live.svelte.ts';
	import { setLive } from '#lib/api/context.ts';
	import { api } from '#lib/api/services.ts';
	import { setUploads, Uploads } from '#lib/features/files/uploads.svelte.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Places from '#lib/ui/shells/Places.svelte';

	let { data, children } = $props();
	countPages();
	const i18n = useI18n();

	let live = $state.raw<Live>();
	const listeners = new Set<() => void>();
	setLive({
		get online() {
			return live?.online ?? false;
		},
		/** Runs when something in a workspace may have changed. */
		listen(listener: () => void) {
			listeners.add(listener);
			return () => listeners.delete(listener);
		},
	});

	const uploads = setUploads(
		new Uploads(api.files, () => {
			for (const listener of listeners) listener();
		}),
	);
	onMount(() => () => uploads.stop());

	onMount(() => {
		let gone = false;
		let stop = () => {};
		// Loaded after the page works, since it is only for changes from elsewhere.
		void import('#lib/api/broker.ts').then(async ({ brokerLive }) => {
			const connection = await brokerLive();
			if (gone) return;
			connection.listen((signal) => {
				void refresh(`live:${signal}`);
				if (signal === 'changes') for (const listener of listeners) listener();
			});
			stop = connection.start();
			live = connection;
		});
		return () => {
			gone = true;
			stop();
		};
	});

	const at = $derived(page.url.pathname);
	const places = $derived([
		{ href: '/home', text: i18n.words.dashboard.title, icon: 'pin' as const, chosen: at.startsWith('/home') },
		{ href: '/projects', text: i18n.words.projects.projects, icon: 'folder' as const, chosen: at.startsWith('/projects') },
		{ href: '/crew', text: i18n.words.crew.crew, icon: 'users' as const, chosen: at.startsWith('/crew') },
		{ href: '/settings', text: i18n.words.settings.settings, icon: 'settings' as const, chosen: at.startsWith('/settings') },
		...(data.isAdmin
			? [{ href: '/admin', text: i18n.words.admin.title, icon: 'shield' as const, chosen: at.startsWith('/admin') }]
			: []),
	]);
</script>

<svelte:window
	ononline={() => {
		live?.hurry();
		uploads.hurry();
	}}
	onbeforeunload={(event) => {
		if (uploads.busy) event.preventDefault();
	}}
/>
<svelte:document
	onvisibilitychange={() => {
		if (document.visibilityState === 'visible') live?.seen();
	}}
/>

<Places label={i18n.words.ui.places} {places} bar={at.split('/').length > 2 ? 'hidden' : 'shown'}>{@render children()}</Places>
