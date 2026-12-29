import { bindings, defineConfig } from 'cf/config';

// Where the website runs. `vite build --mode staging` makes the one for staging.
export default defineConfig(({ mode }) => {
	const server = process.env.SERVER_URL ?? 'http://localhost:8090';
	// Not a guess, once this is a real website.
	const storage = process.env.STORAGE_URL ?? (process.env.SERVER_URL ? '' : 'http://localhost:9010');
	return {
		worker: {
			name: mode === 'staging' ? 'nomibot-web-staging' : 'nomibot-web',
			compatibilityDate: '2026-12-01',
			compatibilityFlags: ['nodejs_compat'],
			// Runs near the server, since most pages ask it something.
			placement: { mode: 'smart' },
			observability: { enabled: true },
			env: { SERVER_URL: bindings.text(server), STORAGE_URL: bindings.text(storage) },
		},
	};
});
