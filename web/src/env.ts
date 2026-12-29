import { defineEnvVars } from '@sveltejs/kit/env';

export const variables = defineEnvVars({
	SERVER_URL: {
		description: 'Where the Rust server is. Only the website itself talks to it, never the browser.',
		schema: (value) => new URL(value ?? 'http://localhost:8090').origin,
	},
	STORAGE_URL: {
		description: 'Where files are: the same as `S3_ENDPOINT` of the server. The browser sends them there itself. Empty without files.',
		schema: (value) => (value === '' ? '' : new URL(value ?? 'http://localhost:9010').origin),
	},
});
