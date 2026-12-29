// A first page on the website: a list with every state. What it looks like from there is up to you.

const camelCase = (name) => name.replace(/_([a-z0-9])/g, (_, letter) => letter.toUpperCase());

function title({ camel, fields }) {
  const texts = fields.filter((field) => field.type === 'text');
  const field = texts.find((text) => !text.optional) ?? texts[0];
  if (!field) return `words.${camel}`;
  return `record.${camelCase(field.name)}${field.optional ? ` || words.${camel}` : ''}`;
}

export function webFiles(feature) {
  const { name, kebab, camel, service, words } = feature;
  const route = `web/src/routes/(app)/${kebab}`;
  return {
    [`${route}/+page.ts`]: `import { reads } from '#lib/api/client.ts';
import { maybe } from '#lib/api/load.ts';
import { allPages } from '#lib/api/pages.ts';
import { ${service} } from '$proto/${name}_pb.ts';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ fetch, parent, depends }) => {
	depends('live:changes');
	const { workspace } = await parent();
	const service = reads(${service}, fetch);
	return { list: await maybe(allPages((afterId) => service.list({ workspaceId: workspace.id, afterId }))) };
};
`,
    [`${route}/+page.svelte`]: `<script lang="ts">
	import { refresh } from '#lib/api/refresh.ts';
	import { APP_NAME } from '#lib/app.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Empty from '#lib/ui/blocks/Empty.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';

	let { data } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.${camel});
</script>

<svelte:head><title>{words.${camel}} – {APP_NAME}</title></svelte:head>

<Screen title={words.${camel}}>
	{#if data.list.refused}
		<Empty icon="alert" title={i18n.reason(data.list.refused)}>
			{#snippet action()}
				<Button text={i18n.words.ui.tryAgain} variant="secondary" onclick={() => refresh('live:changes')} />
			{/snippet}
		</Empty>
	{:else if data.list.value?.items.length}
		{#if data.list.value.more}<div class="notice"><Notice text={words.tooMany} tone="neutral" icon="alert" /></div>{/if}
		<ul>
			{#each data.list.value.items as record (record.id)}
				<li><Row title={${title(feature)}} /></li>
			{/each}
		</ul>
	{:else}
		<Empty icon="folder" title={words.none} />
	{/if}
</Screen>

<style>
	.notice {
		padding: 12px 16px;
		border-bottom: 1px solid var(--ui-border);
	}

	li {
		border-bottom: 1px solid var(--ui-border);
		content-visibility: auto;
		contain-intrinsic-height: auto 57px;
	}
</style>
`,
    [`web/e2e/${kebab}.spec.ts`]: `import { expect, test } from '@playwright/test';
import { newEmail, signUp } from './people.ts';

test('${words.toLowerCase()} have a place in the menu, and say so when there are none', async ({ page }) => {
	await signUp(page, newEmail('ayu'), 'Ayu');
	await page.getByRole('link', { name: '${words}', exact: true }).click();
	await expect(page.getByRole('heading', { name: '${words}', exact: true })).toBeVisible();
	await expect(page.getByText('No ${words.toLowerCase()} yet')).toBeVisible();
	await page.reload();
	await expect(page.getByText('No ${words.toLowerCase()} yet')).toBeVisible();
});
`,
  };
}
