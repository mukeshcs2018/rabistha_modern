import { defineConfig } from 'vitest/config';
import { loadEnv } from 'vite';
import tailwindcss from '@tailwindcss/vite';
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';

export default defineConfig(({ mode }) => {
	// Load variables from the repository-root .env file (fallback defaults keep CI builds self-contained).
	const env = loadEnv(mode, '..', '');
	const apiInternalUrl = env.API_INTERNAL_URL || 'http://127.0.0.1:8080';
	const host = env.HOST || '127.0.0.1';
	const parsedPort = Number(env.PORT || 3000);
	const port = Number.isInteger(parsedPort) && parsedPort > 0 ? parsedPort : 3000;

	return {
		envDir: '..',
		plugins: [
			tailwindcss(),
			sveltekit({
				env: {
					dir: '..'
				},
				compilerOptions: {
					runes: ({ filename }) =>
						filename.split(/[/\\]/).includes('node_modules') ? undefined : true
				},
				adapter: adapter({
					out: 'build'
				})
			})
		],
		server: {
			host,
			port,
			strictPort: true,
			proxy: {
				'/api': {
					target: apiInternalUrl,
					changeOrigin: false
				},
				'/media': {
					target: apiInternalUrl,
					changeOrigin: false
				}
			}
		},
		test: {
			expect: { requireAssertions: true },
			projects: [
				{
					extends: './vite.config.ts',
					test: {
						name: 'server',
						environment: 'node',
						include: ['src/**/*.{test,spec}.{js,ts}'],
						exclude: ['src/**/*.svelte.{test,spec}.{js,ts}']
					}
				}
			]
		}
	};
});
