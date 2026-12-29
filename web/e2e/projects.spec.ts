import { expect, test } from '@playwright/test';
import { another, createProject, newEmail, signUp } from './people.ts';

test('a project created in one browser shows up in another', async ({ page, browser }) => {
	const email = newEmail('ayu');
	await signUp(page, email, 'Ayu');
	const second = await another(browser, email);
	await createProject(page, 'Launch Plan', 'Ship v1');
	await second.goto('/projects');
	await expect(second.getByRole('link', { name: /Launch Plan/ })).toBeVisible({ timeout: 10_000 });
	await second.context().close();
});
