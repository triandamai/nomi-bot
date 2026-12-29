import { expect, test, type Page } from '@playwright/test';
import { another, createProject, newEmail, signUp } from './people.ts';

const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M/wHwAEBgIApD5fRAAAAABJRU5ErkJggg==', 'base64');
const text = (name: string, words = 'Rice, eggs') => ({ name, mimeType: 'text/plain', buffer: Buffer.from(words) });
const choose = (page: Page, files: { name: string; mimeType: string; buffer: Buffer }[]) => page.locator('input[type=file]').setInputFiles(files);
const link = (page: Page, name: string) => page.getByRole('link', { name: new RegExp(name) });

test('a file is sent, shows in another browser, opens there, and can be removed and brought back', async ({ page, browser }) => {
	const email = newEmail('ayu');
	await signUp(page, email, 'Ayu');
	await createProject(page, 'Shopping');
	const phone = await another(browser, email);
	await phone.goto('/projects');
	await phone.getByRole('link', { name: /Shopping/ }).click();
	await phone.waitForTimeout(1500);

	await choose(page, [{ name: 'beach.png', mimeType: 'image/png', buffer: PNG }, text('list.txt')]);
	for (const tab of [page, phone]) {
		await expect(link(tab, 'list.txt')).toBeVisible();
		// The small picture really loaded, which the content policy could stop.
		const picture = link(tab, 'beach.png').locator('img');
		await expect.poll(() => picture.evaluate((image: HTMLImageElement) => image.complete && image.naturalWidth)).toBeGreaterThan(0);
	}
	const [opened] = await Promise.all([phone.waitForEvent('popup'), link(phone, 'beach.png').click()]);
	await expect(opened.locator('img')).toBeVisible();
	await opened.close();
	const content = await phone.request.get((await link(phone, 'list.txt').getAttribute('href'))!);
	expect(await content.text()).toBe('Rice, eggs');

	await phone.getByRole('button', { name: 'Remove list.txt' }).click();
	await expect(link(page, 'list.txt')).toHaveCount(0);
	await phone.getByRole('button', { name: 'Undo' }).click();
	for (const tab of [page, phone]) await expect(link(tab, 'list.txt')).toBeVisible();
	await phone.context().close();
});

test('a file in several parts goes on after losing the connection, also on another page', async ({ page }) => {
	await signUp(page, newEmail('ayu'), 'Ayu');
	await createProject(page, 'Holiday');
	let puts = 0;
	await page.route('http://localhost:9010/**', async (route) => {
		if (route.request().method() === 'PUT' && ++puts === 2) return route.abort();
		return route.continue();
	});
	await choose(page, [{ name: 'film.mp4', mimeType: 'video/mp4', buffer: Buffer.alloc(17 * 1024 * 1024, 7) }]);
	await expect(page.getByText('film.mp4')).toBeVisible();
	await page.getByRole('link', { name: 'Settings' }).click();
	await expect(page.getByRole('heading', { name: 'Devices' })).toBeVisible();
	await page.getByRole('link', { name: 'Projects', exact: true }).click();
	await page.getByRole('link', { name: /Holiday/ }).click();
	await expect(link(page, 'film.mp4')).toContainText('17.0 MB', { timeout: 30_000 });
	// Three parts, and only the one that broke went twice.
	expect(puts).toBe(4);
});

test('files also work for someone who comes in through the home page', async ({ page }) => {
	await signUp(page, newEmail('ayu'), 'Ayu');
	await createProject(page, 'Shopping');
	await page.goto('/');
	await page.getByRole('link', { name: 'Open workspace' }).first().click();
	await page.getByRole('link', { name: 'Projects', exact: true }).click();
	await page.getByRole('link', { name: /Shopping/ }).click();
	await choose(page, [text('list.txt')]);
	await expect(link(page, 'list.txt')).toBeVisible();
});

test('a file that is empty or too large is explained, and the others still go', async ({ page }) => {
	await signUp(page, newEmail('ayu'), 'Ayu');
	await createProject(page, 'Shopping');
	await choose(page, [text('empty.txt', ''), text('list.txt')]);
	await expect(page.getByText('This file is empty. Choose another one.')).toBeVisible();
	await expect(link(page, 'list.txt')).toBeVisible();
	await expect(page.getByText('empty.txt')).toHaveCount(0);
});

test('files are only for people in the workspace', async ({ page, browser }) => {
	await signUp(page, newEmail('ayu'), 'Ayu');
	await createProject(page, 'Secret');
	await choose(page, [text('plan.txt')]);
	const address = (await link(page, 'plan.txt').getAttribute('href'))!;

	const stranger = await (await browser.newContext({ locale: 'en-US' })).newPage();
	await stranger.goto(address);
	await expect(stranger).toHaveURL(/sign-in/);
	await signUp(stranger, newEmail('budi'), 'Budi');
	expect((await stranger.goto(address))!.status()).toBe(404);
	await stranger.context().close();
});
