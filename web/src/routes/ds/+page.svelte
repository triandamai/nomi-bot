<script lang="ts">
	import Actions from '#lib/ui/blocks/Actions.svelte';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Empty from '#lib/ui/blocks/Empty.svelte';
	import FileRow from '#lib/ui/blocks/FileRow.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import { icons, type IconName } from '#lib/ui/icons.ts';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Choice from '#lib/ui/primitives/Choice.svelte';
	import Field from '#lib/ui/primitives/Field.svelte';
	import Icon from '#lib/ui/primitives/Icon.svelte';
	import IconButton from '#lib/ui/primitives/IconButton.svelte';
	import Search from '#lib/ui/primitives/Search.svelte';
	import Skeleton from '#lib/ui/primitives/Skeleton.svelte';
	import Writing from '#lib/ui/primitives/Writing.svelte';
	import Dialog from '#lib/ui/shells/Dialog.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';

	// Every shared component in every state, for the people who build with them. Only in English.
	const tones = ['neutral', 'accent', 'warn', 'danger'] as const;
	const variants = ['primary', 'secondary', 'quiet', 'danger'] as const;
	const colors = ['bg', 'surface', 'surface-2', 'surface-hover', 'border-strong', 'text', 'text-2', 'text-3', 'accent', 'accent-soft', 'warn', 'danger'];
	let theme = $state('system');
	let text = $state('Shopping');
	let search = $state('');
	let pinned = $state(true);
	let open = $state<'dialog' | 'toast' | null>(null);

	$effect(() => {
		document.documentElement.dataset.theme = theme;
	});
</script>

<svelte:head>
	<title>Design system</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<main class="whole">
	<Screen title="Design system">
		{#snippet actions()}<IconButton icon="pin" label="Pin" pressed={pinned} onclick={() => (pinned = !pinned)} />{/snippet}
		<Page>
			<Choice
				label="Theme"
				value={theme}
				options={['system', 'light', 'dark'].map((value) => ({ value, text: value[0]!.toUpperCase() + value.slice(1) }))}
				onchange={(value) => (theme = value)}
			/>
			<section>
				<h2>Colors</h2>
				<div class="line">
					{#each colors as color (color)}
						<span class="color"><i style:background="var(--ui-{color})"></i>{color}</span>
					{/each}
				</div>
			</section>
			<section>
				<h2>Text</h2>
				<p class="large">Large, for titles</p>
				<p>Medium, for almost everything</p>
				<p class="small">Small, for details</p>
			</section>
			<section>
				<h2>Buttons</h2>
				<div class="line">{#each variants as variant (variant)}<Button text={variant} {variant} />{/each}</div>
				<div class="line">
					<Button text="With an icon" icon="plus" />
					<Button text="Busy" busy />
					<Button text="Off" enabled={false} />
					<Button text="A link" variant="secondary" href="#top" />
				</div>
				<Actions>
					<Button text="Discard" variant="secondary" />
					<Button text="Save a copy" variant="secondary" />
					<Button text="Save" />
				</Actions>
			</section>
			<section>
				<h2>Inputs</h2>
				<Field label="Title" bind:value={text} />
				<Field label="New password" kind="new-password" value="" hint="At least 10 characters." />
				<Search label="Search projects" bind:value={search} />
				<Writing label="Write" size="title" value={text} oninput={(value) => (text = value)} />
			</section>
			<section>
				<h2>Badges and icons</h2>
				<div class="line">{#each tones as tone (tone)}<Badge text={tone} {tone} />{/each}</div>
				<div class="line">{#each Object.keys(icons) as IconName[] as name (name)}<span title={name}><Icon {name} size={20} /></span>{/each}</div>
			</section>
			<section>
				<h2>Notices</h2>
				{#each tones as tone (tone)}<Notice text="Someone changed this project while you were editing." {tone} />{/each}
				<Notice text="You're invited to Book club" tone="accent" icon="mail">
					{#snippet actions()}<Button text="Join" />{/snippet}
				</Notice>
			</section>
			<Card title="A card with rows">
				<Row title="Ayu Lestari" detail="ayu@example.com" onclick={() => {}}>
					{#snippet end()}<Badge text="Owner" /><Icon name="chevronRight" />{/snippet}
				</Row>
				<Row title="Chosen" chosen onclick={() => {}} />
				<Row title="Only to read" icon="computer" />
			</Card>
			<Card title="Files">
				<FileRow name="beach.jpg" detail="2.4 MB" kind="picture" href="/ds">
					{#snippet actions()}<IconButton icon="close" label="Remove beach.jpg" />{/snippet}
				</FileRow>
				<FileRow name="film.mp4" detail="The workspace is full. Remove files you no longer need, then try again." tone="danger">
					{#snippet actions()}<IconButton icon="retry" label="Send film.mp4 again" /><IconButton icon="close" label="Remove film.mp4" />{/snippet}
				</FileRow>
				<FileRow name="voice.m4a" detail="Still being sent from another device" />
			</Card>
			<Card title="Loading and empty">
				<div class="pad"><Skeleton height={24} width={200} /></div>
				<Empty icon="folder" title="No projects yet" text="Create one to get started.">
					{#snippet action()}<Button text="New project" icon="plus" />{/snippet}
				</Empty>
			</Card>
			<section>
				<h2>On top of the screen</h2>
				<div class="line">
					<Button text="Open a dialog" variant="secondary" onclick={() => (open = 'dialog')} />
					<Button text="Show a message" variant="secondary" onclick={() => (open = 'toast')} />
				</div>
			</section>
		</Page>
	</Screen>
</main>

{#if open === 'dialog'}
	<Dialog title="Sign out?" onclose={() => (open = null)}>
		<p>Your workspace data stays in your account.</p>
		{#snippet actions()}
			<Button text="Cancel" variant="secondary" onclick={() => (open = null)} />
			<Button text="Sign out" variant="danger" onclick={() => (open = null)} />
		{/snippet}
	</Dialog>
{:else if open === 'toast'}
	<Toast text="Project deleted" action="Undo" ongone={() => (open = null)} />
{/if}

<style>
	.whole {
		height: 100dvh;
	}

	section {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 12px;
	}

	.line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}

	.large {
		font-size: var(--ui-text-lg);
		font-weight: var(--ui-weight-medium);
	}

	.small {
		color: var(--ui-text-2);
		font-size: var(--ui-text-sm);
	}

	.color {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		width: 136px;
		font-size: var(--ui-text-sm);
	}

	i {
		width: 24px;
		height: 24px;
		border: 1px solid var(--ui-border-strong);
		border-radius: var(--ui-r-sm);
	}

	.pad {
		padding: 16px;
	}
</style>
