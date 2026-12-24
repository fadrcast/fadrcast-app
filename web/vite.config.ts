// SPDX-License-Identifier: AGPL-3.0-only
import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

// The API of a Fadrcast started with `cargo run`.
const api = process.env.FADRCAST_URL ?? 'http://127.0.0.1:8080';

export default defineConfig({
	plugins: [
		// A single page for every address: Fadrcast serves files only, and compiles them in.
		sveltekit({ adapter: adapter({ fallback: 'index.html' }) })
	],
	server: { proxy: { '/api': api, '/covers': api } }
});
