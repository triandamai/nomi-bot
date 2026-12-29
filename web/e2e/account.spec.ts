import { expect, test } from '@playwright/test';
import { another, newEmail, signUp } from './people.ts';

test('tokens never reach a script, and signing out ends the session', async ({ page }) => {
	const answers: string[] = [];
	page.on('response', async (response) => {
		if (response.url().includes('/api/accounts/')) answers.push((await response.body().catch(() => Buffer.alloc(0))).toString('latin1'));
	});
	await signUp(page, newEmail('ayu'), 'Ayu');
	const cookies = (await page.context().cookies()).filter(({ name }) => ['access', 'refresh'].includes(name));
	expect(cookies.map(({ httpOnly, sameSite }) => [httpOnly, sameSite])).toEqual([[true, 'Lax'], [true, 'Lax']]);
	const seen = [await page.content(), await page.evaluate(() => document.cookie), ...answers].join('\n');
	for (const { value } of cookies) expect(seen).not.toContain(value);

	await page.getByRole('link', { name: 'Settings' }).click();
	await page.getByRole('button', { name: 'Sign out', exact: true }).click();
	await page.getByRole('dialog').getByRole('button', { name: 'Sign out' }).click();
	await expect(page.getByRole('link', { name: 'Create account' })).toBeVisible();
	await page.goto('/home');
	await expect(page).toHaveURL(/sign-in$/);
});

test('a wrong password is explained at the input, in plain words', async ({ page }) => {
	await page.goto('/sign-in');
	await page.getByLabel('Email').fill(newEmail('nobody'));
	await page.getByLabel('Password', { exact: true }).fill('not the password');
	await page.getByRole('button', { name: 'Sign in' }).click();
	const input = page.getByLabel('Password', { exact: true });
	await expect(input).toHaveAttribute('aria-invalid', 'true');
	await expect(input).toBeFocused();
	await expect(page.getByText("The email or password isn't right.")).toBeVisible();
});

test('signing out a browser from another one ends it there', async ({ page, browser }) => {
	const email = newEmail('ayu');
	await signUp(page, email, 'Ayu');
	const phone = await another(browser, email);
	await page.goto('/settings');
	await page.getByRole('button', { name: /^Sign out Chrome/ }).click();
	await expect(page.getByRole('button', { name: /^Sign out Chrome/ })).toHaveCount(0);
	await phone.goto('/settings');
	await expect(phone).toHaveURL(/sign-in$/);
	await phone.context().close();
});

test('theme and language are chosen once and are right from the first moment', async ({ page }) => {
	await signUp(page, newEmail('ayu'), 'Ayu');
	await page.goto('/settings');
	await page.getByRole('radio', { name: 'Dark' }).check();
	await page.getByRole('radio', { name: 'Indonesia' }).check();
	await expect(page.getByRole('heading', { name: 'Pengaturan' })).toBeVisible();
	const html = await (await page.request.get('/settings')).text();
	expect(html).toContain('lang="id" data-theme="dark"');
	expect(html).toContain('Pengaturan');
});

test('someone is invited to a workspace, joins, gets another role and is removed', async ({ page, browser }) => {
	const budi = newEmail('budi');
	const other = await (await browser.newContext({ locale: 'en-US' })).newPage();
	await Promise.all([signUp(page, newEmail('ayu'), 'Ayu'), signUp(other, budi, 'Budi')]);

	await page.goto('/settings');
	await page.getByRole('button', { name: /Only you/ }).click();
	await page.getByRole('button', { name: 'New workspace' }).click();
	await page.getByLabel('Name', { exact: true }).fill('Book club');
	await page.getByRole('button', { name: 'Create' }).click();
	await page.getByRole('link', { name: 'Members' }).click();
	await page.getByRole('button', { name: 'Invite someone' }).click();
	await page.getByLabel('Email').fill(budi);
	await page.getByRole('button', { name: 'Send invitation' }).click();
	await expect(page.getByRole('button', { name: `Cancel the invitation for ${budi}` })).toBeVisible();

	await other.goto('/settings');
	await other.getByRole('button', { name: 'Join' }).click();
	await expect(other.getByRole('button', { name: /Book club/ })).toBeVisible();

	await page.reload();
	await page.getByRole('button', { name: /Budi/ }).click();
	await page.getByRole('dialog').getByRole('radio', { name: 'Admin' }).check();
	await page.getByRole('button', { name: 'Save' }).click();
	await expect(page.getByRole('button', { name: /Budi.*Admin/ })).toBeVisible();
	await page.getByRole('button', { name: /Budi/ }).click();
	await page.getByRole('button', { name: 'Remove' }).click();
	await page.getByRole('dialog').getByRole('button', { name: 'Remove' }).click();
	await expect(page.getByText('Budi')).toHaveCount(0);
	// Their page changes by itself.
	await expect(other.getByRole('button', { name: /Budi Only you/ })).toBeVisible();
	await other.context().close();
});

test('pressing a button before the page has fully loaded loses nothing', async ({ page }) => {
	await page.route(/_app\/.*\.js/, async (route) => {
		await new Promise((done) => setTimeout(done, 1500));
		await route.continue();
	});
	await page.goto('/sign-in?create', { waitUntil: 'commit' });
	await page.getByLabel('Email').fill('ayu@example.com');
	await page.getByLabel('Email').press('Enter');
	await page.getByRole('button', { name: 'Send code' }).click({ force: true });
	await page.waitForLoadState('load');
	await expect(page).toHaveURL(/sign-in\?create$/);
	await expect(page.getByLabel('Email')).toHaveValue('ayu@example.com');
	// And it works once it can.
	await page.getByRole('button', { name: 'I have an account' }).click();
	await expect(page.getByLabel('Email')).toHaveValue('ayu@example.com');
});

test('a session that needs renewing is renewed for everything a page asks at once', async ({ page }) => {
	await signUp(page, newEmail('ayu'), 'Ayu');
	for (let times = 0; times < 5; times++) {
		await page.context().clearCookies({ name: 'access' });
		await page.getByRole('link', { name: 'Settings' }).click();
		await expect(page.getByText('This device')).toBeVisible({ timeout: 5000 });
		await page.getByRole('link', { name: 'Home' }).click();
		await expect(page.getByText('All caught up')).toBeVisible({ timeout: 5000 });
	}
});
