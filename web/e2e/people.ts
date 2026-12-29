import { expect, type Browser, type BrowserContextOptions, type Page } from '@playwright/test';

/** Only for accounts made here. */
const PASSWORD = 'only for these tests';
const MAILBOX = process.env.MAILBOX_URL ?? 'http://localhost:8026';

export const newEmail = (name: string) => `${name}-${Date.now()}-${Math.random().toString(36).slice(2, 8)}@example.com`;

/** The newest six-digit code sent to an address. */
export async function codeFor(email: string): Promise<string> {
	for (let tries = 0; tries < 50; tries++) {
		const found = await (await fetch(`${MAILBOX}/api/v1/search?query=${encodeURIComponent(`to:"${email}"`)}`)).json();
		if (found.messages?.length) {
			const mail = await (await fetch(`${MAILBOX}/api/v1/message/${found.messages[0].ID}`)).json();
			const code = /\b\d{6}\b/.exec(mail.Text)?.[0];
			if (code) return code;
		}
		await new Promise((done) => setTimeout(done, 200));
	}
	throw new Error('no code arrived');
}

/** Creates an account the way a person does, and ends on Home. */
export async function signUp(page: Page, email: string, name: string) {
	await page.goto('/sign-in?create');
	await page.getByLabel('Email').fill(email);
	await page.getByRole('button', { name: 'Send code' }).click();
	await page.getByLabel('Code').fill(await codeFor(email));
	await page.getByLabel('Your name').fill(name);
	await page.getByLabel('Password (optional)').fill(PASSWORD);
	await page.getByRole('button', { name: 'Create account' }).click();
	await expect(page.getByRole('heading', { name: 'Home', exact: true })).toBeVisible();
}

/** The same person in another browser. */
export async function another(browser: Browser, email: string, options: BrowserContextOptions = {}): Promise<Page> {
	const page = await (await browser.newContext({ locale: 'en-US', ...options })).newPage();
	await page.goto('/sign-in');
	await page.getByLabel('Email').fill(email);
	await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
	await page.getByRole('button', { name: 'Sign in' }).click();
	await expect(page.getByRole('heading', { name: 'Home', exact: true })).toBeVisible();
	return page;
}

export async function createProject(page: Page, name: string, description = '') {
	await page.goto('/projects');
	await page.getByRole('button', { name: 'New project' }).first().click();
	await page.getByLabel('Project name').fill(name);
	if (description) await page.getByLabel('Description').fill(description);
	await page.getByRole('dialog').getByRole('button', { name: 'Create' }).click();
	await expect(page.getByRole('link', { name: new RegExp(name) })).toBeVisible();
}
