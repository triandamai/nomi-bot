import { defineConfig } from '@playwright/test';

const SERVER_URL = process.env.SERVER_URL ?? 'http://localhost:8090';
const STORAGE_URL = process.env.STORAGE_URL ?? 'http://localhost:9010';
// The same tests on what is really used: `npm run build:cloudflare`, then `E2E_TARGET=cloudflare npm run test:e2e`.
const cloudflare = process.env.E2E_TARGET === 'cloudflare';

/** Tests the built website against the real server, broker and mailbox. See the `svelte-ui` skill for how to start them. */
export default defineConfig({
	testDir: 'e2e',
	fullyParallel: true,
	forbidOnly: !!process.env.CI,
	workers: process.env.CI ? 2 : 4,
	reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : 'list',
	expect: { timeout: 10_000 },
	use: { baseURL: 'http://localhost:4180', locale: 'en-US', trace: 'retain-on-failure' },
	webServer: {
		command: cloudflare ? 'npm run preview:cloudflare -- --port 4180 --strictPort' : 'node build',
		port: 4180,
		env: { PORT: '4180', ORIGIN: 'http://localhost:4180', SERVER_URL, STORAGE_URL },
		reuseExistingServer: false,
		timeout: 60_000,
	},
});
