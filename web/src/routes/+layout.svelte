<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import '../app.css';
	import { page } from '$app/state';
	import type { Session } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Player from '#lib/components/Player.svelte';
	import Welcome from '#lib/components/Welcome.svelte';
	import { live } from '#lib/live.svelte.ts';
	import { session, signedIn } from '#lib/session.svelte.ts';
	import { attempt, dismiss, toasts } from '#lib/toast.svelte.ts';
	import { untrack } from 'svelte';

	let { children } = $props();
	let unreachable = $state('');

	const pages = [
		{
			href: '/',
			name: 'Antenne',
			icon: 'M12 12m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M7.800 16.200a6 6 0 0 1 0-8.400M16.200 7.800a6 6 0 0 1 0 8.400M5 19a10 10 0 0 1 0-14M19 5a10 10 0 0 1 0 14'
		},
		{
			href: '/library',
			name: 'Bibliothèque',
			icon: 'M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0a3 3 0 0 1 6 0M20 16a3 3 0 1 1-6 0a3 3 0 0 1 6 0'
		},
		{ href: '/playlists', name: 'Playlists', icon: 'M4 6h16M4 12h10M4 18h7M17 13v8l5-4z' },
		{ href: '/schedule', name: 'Planning', icon: 'M4 5h16v16H4zM4 10h16M9 3v4M15 3v4' },
		{ href: '/statistics', name: 'Statistiques', icon: 'M4 20h16M7 20v-7M12 20V5M17 20v-10' },
		{
			href: '/settings',
			name: 'Réglages',
			icon: 'M4 7h9M17 7h3M4 17h3M11 17h9M15 7m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M9 17m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0'
		}
	];

	async function load() {
		unreachable = '';
		try {
			signedIn(await get<Session>('/session'));
		} catch (error) {
			unreachable = error instanceof Error ? error.message : String(error);
		}
	}
	load();

	const signed = $derived(!!session.user);
	$effect(() => {
		if (!signed) return;
		untrack(() => live.start());
		return () => live.stop();
	});

	const logout = () =>
		attempt(async () => {
			await call('DELETE', '/session');
			session.user = null;
		});

	const here = (href: string) =>
		href === '/' ? page.url.pathname === '/' : page.url.pathname.startsWith(href);
</script>

{#if unreachable}
	<main class="empty">
		<p>{unreachable}</p>
		<button class="button" onclick={load}>Réessayer</button>
	</main>
{:else if session.user === null}
	<Welcome />
{:else if session.user}
	<div class="app">
		<nav aria-label="Principale">
			<a class="brand" href="/">
				<img src="/favicon.svg" alt="" width="28" height="28" /> <span>Fadrcast</span>
			</a>
			<ul>
				{#each pages as { href, name, icon } (href)}
					<li>
						<a {href} aria-current={here(href) ? 'page' : undefined}>
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d={icon} /></svg>
							<span>{name}</span>
						</a>
					</li>
				{/each}
			</ul>
			<button class="button button--quiet leave" onclick={logout}>Se déconnecter</button>
		</nav>
		<main>
			{#if live.stale}
				<p class="stale" role="status">
					Connexion au serveur perdue. Les informations affichées peuvent être périmées.
				</p>
			{/if}
			{@render children()}
		</main>
		<div class="bar"><Player /></div>
	</div>
{/if}

<div class="toasts" aria-live="polite">
	{#each toasts as { id, text, bad } (id)}
		<button class={{ bad }} onclick={() => dismiss(id)}>{text}</button>
	{/each}
</div>

<style>
	.app {
		display: grid;
		grid-template: 1fr auto / 13.5rem 1fr;
		height: 100dvh;
	}
	nav {
		display: flex;
		flex-direction: column;
		gap: 1.2rem;
		padding: 1.1rem 0.7rem;
		border-right: 1px solid var(--line);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding-inline: 0.5rem;
		font-size: 1.1rem;
		font-weight: 650;
		letter-spacing: -0.01em;
		text-decoration: none;
	}
	ul {
		display: grid;
		gap: 0.15rem;
	}
	li a {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		padding: 0.5rem 0.6rem;
		border-radius: 8px;
		color: var(--ink-2);
		text-decoration: none;
	}
	li a:hover {
		background: var(--sunken);
	}
	li a[aria-current] {
		background: var(--accent-wash);
		color: var(--ink);
		font-weight: 600;
	}
	li svg {
		flex: none;
		width: 1.25rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	li a[aria-current] svg {
		stroke: var(--accent);
	}
	.leave {
		margin-top: auto;
		justify-content: flex-start;
		color: var(--ink-3);
	}
	main {
		overflow-y: auto;
		padding: 1.5rem clamp(1rem, 3vw, 2.2rem) 2.5rem;
	}
	.bar {
		grid-column: 1 / -1;
	}
	.stale {
		margin-bottom: 1rem;
		padding: 0.6rem 0.9rem;
		border-radius: 8px;
		background: var(--critical-wash);
		color: var(--critical);
	}
	.toasts {
		position: fixed;
		inset: auto 1rem 5.2rem auto;
		display: grid;
		gap: 0.5rem;
		justify-items: end;
		z-index: 10;
	}
	.toasts button {
		max-width: 26rem;
		padding: 0.6rem 0.95rem;
		border: 0;
		border-radius: 8px;
		background: var(--ink);
		color: var(--page);
		text-align: left;
		cursor: pointer;
	}
	.toasts .bad {
		background: var(--critical);
	}
	@media (max-width: 48rem) {
		.app {
			grid-template: 1fr auto auto / 1fr;
		}
		main {
			grid-row: 1;
		}
		.bar {
			grid-row: 2;
		}
		nav {
			grid-row: 3;
			padding: 0.3rem;
			border: 0;
			border-top: 1px solid var(--line);
		}
		.brand,
		.leave {
			display: none;
		}
		ul {
			display: flex;
		}
		li {
			flex: 1;
			min-width: 0;
		}
		li a {
			flex-direction: column;
			gap: 0.15rem;
			padding: 0.35rem 0.1rem;
			font-size: 0.68rem;
		}
		.toasts {
			inset: auto 1rem 9rem 1rem;
		}
	}
</style>
