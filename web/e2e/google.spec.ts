import { expect, test, type Page } from '@playwright/test';
import { newEmail, signUp } from './people.ts';

// Google is the stand-in from `infra/google`, which asks who you are.

/** The server sends people back to WEBSITE_URL, which is the development server's address. */
async function comeBackHere(page: Page) {
	await page.route('**/choose?*', async (route) => {
		const response = await route.fetch({ maxRedirects: 0 });
		const location = response.headers()['location']!.replace(':5180', ':4180');
		await route.fulfill({ status: 303, headers: { location } });
	});
}

async function beSomeone(page: Page, email: string, name: string) {
	await page.getByLabel('Email').fill(email);
	await page.getByLabel('Name').fill(name);
}

test('someone new signs in with Google, and finds the same account again', async ({ page, context }) => {
	await comeBackHere(page);
	const email = newEmail('ayu');
	for (const time of ['first', 'second']) {
		await page.goto('/sign-in');
		await page.getByRole('button', { name: 'Continue with Google' }).click();
		await beSomeone(page, email, 'Ayu');
		await page.getByRole('button', { name: 'Continue' }).click();
		await expect(page.getByRole('heading', { name: 'Home', exact: true }), time).toBeVisible();
		expect(new URL(page.url()).search).toBe('');
		await page.goto('/settings');
		await expect(page.getByText(email).first()).toBeVisible();
		await context.clearCookies();
	}
});

test('an address Google can not vouch for does not open the account it belongs to', async ({ page, context }) => {
	await comeBackHere(page);
	const email = newEmail('budi');
	await signUp(page, email, 'Budi');
	await context.clearCookies();
	await page.goto('/sign-in');
	await page.getByRole('button', { name: 'Continue with Google' }).click();
	await beSomeone(page, email, 'Not Budi');
	await page.getByLabel("Google can't vouch").check();
	await page.getByRole('button', { name: 'Continue' }).click();
	await expect(page.getByText("Google can't confirm this email address. Use a code sent to it instead.")).toBeVisible();
});
