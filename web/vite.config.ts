import { fileURLToPath } from 'node:url';
import cloudflare from '@sveltejs/adapter-cloudflare';
import node from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	// The generated messages live outside this folder and must use the same runtime.
	resolve: {
		dedupe: ['@bufbuild/protobuf'],
		alias: { $proto: fileURLToPath(new URL('../proto/gen/typescript', import.meta.url)) },
	},
	server: { port: 5180, strictPort: true, fs: { allow: ['..'] } },
	plugins: [
		sveltekit({
			// Cloudflare for real, Node for tests in a browser on this computer.
			adapter: process.env.DEPLOY_TARGET === 'cloudflare' ? cloudflare() : node(),
			csp: {
				directives: {
					'default-src': ['self'],
					// The browser listens to the broker, whose address is only known when running.
					'connect-src': ['self', 'ws:', 'wss:'],
					'img-src': ['self', 'data:'],
					'style-src': ['self', 'unsafe-inline'],
					'object-src': ['none'],
					'base-uri': ['none'],
					'form-action': ['self'],
					'frame-ancestors': ['none'],
				},
			},
		}),
	],
	test: { include: ['src/**/*.test.ts'], expect: { requireAssertions: true } },
});
