<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import '../app.css';
	import { afterNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import CalendarDays from '@lucide/svelte/icons/calendar-days';
	import ChartColumn from '@lucide/svelte/icons/chart-column';
	import CircleUser from '@lucide/svelte/icons/circle-user';
	import Clock from '@lucide/svelte/icons/clock-3';
	import Ellipsis from '@lucide/svelte/icons/ellipsis';
	import ListMusic from '@lucide/svelte/icons/list-music';
	import Music from '@lucide/svelte/icons/music';
	import Podcast from '@lucide/svelte/icons/podcast';
	import RadioTower from '@lucide/svelte/icons/radio-tower';
	import Server from '@lucide/svelte/icons/server';
	import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
	import Users from '@lucide/svelte/icons/users';
	import type { Session } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import Player from '#lib/components/Player.svelte';
	import Welcome from '#lib/components/Welcome.svelte';
	import { live } from '#lib/live.svelte.ts';
	import { session, signedIn } from '#lib/session.svelte.ts';
	import { current, own } from '#lib/station.svelte.ts';
	import { dismiss, toasts } from '#lib/toast.svelte.ts';
	import { untrack, type Component } from 'svelte';

	let { children } = $props();
	let unreachable = $state('');

	/** `main`: it has its place in the bar at the bottom of a phone. The others are behind « Plus ». */
	const pages = [
		{ href: '', name: 'Antenne', Icon: RadioTower, main: true },
		{ href: '/library', name: 'Bibliothèque', Icon: Music, main: true },
		{ href: '/podcasts', name: 'Podcasts', Icon: Podcast },
		{ href: '/playlists', name: 'Playlists', Icon: ListMusic },
		{ href: '/clocks', name: 'Clocks', Icon: Clock },
		{ href: '/schedule', name: 'Planning', Icon: CalendarDays, main: true },
		{ href: '/statistics', name: 'Statistiques', Icon: ChartColumn, main: true },
		{ href: '/settings', name: 'Réglages', Icon: SlidersHorizontal, managed: true }
	];
	const mine = $derived(pages.filter((entry) => current.managed || !entry.managed));

	const everywhere = [
		{ href: '/teams', name: 'Équipes et stations', Icon: Users },
		{ href: '/server', name: 'Serveur', Icon: Server, server: true },
		{ href: '/account', name: 'Mon compte', Icon: CircleUser }
	];
	const around = $derived(everywhere.filter((entry) => session.user?.is_admin || !entry.server));

	let more = $state(false);
	afterNavigate(() => (more = false));

	async function load() {
		unreachable = '';
		try {
			signedIn(await get<Session>('/session'));
		} catch (error) {
			unreachable = error instanceof Error ? error.message : String(error);
		}
	}
	load();

	const station = $derived(session.user ? current.station?.id : undefined);
	$effect(() => {
		if (!station) return;
		untrack(() => live.start(station));
		return () => live.stop();
	});

	/** The page of the station that is open: `/library`, for example. */
	const section = $derived(page.url.pathname.match(/^\/stations\/\d+(\/[a-z]+)?/)?.[1] ?? '');
	const here = (href: string) => !!page.params.station && section === href;
	/** The page that is open is behind « Plus ». */
	const elsewhere = $derived(!mine.some((entry) => entry.main && here(entry.href)));

	/** Same page, another station. */
	const change = (id: string) => goto(`/stations/${id}${section}`);
</script>

{#if unreachable}
	<main class="empty">
		<p>{unreachable}</p>
		<button class="button" onclick={load}>Réessayer</button>
	</main>
{:else if session.user !== undefined && ['/invitation', '/link'].includes(page.route.id ?? '')}
	{@render children()}
{:else if session.user === null}
	<Welcome />
{:else if session.user}
	<a class="skip" href="#content">Aller au contenu</a>
	<div class="app">
		<nav class="side" aria-label="Principale">
			<a class="brand" href="/">
				<img src="/favicon.svg" alt="" width="28" height="28" /> <span translate="no">Fadrcast</span>
			</a>
			{#if current.station}
				{@render stations()}
				<ul>
					{#each mine as { href, name, Icon } (href)}{@render entry(own(href), name, Icon, here(href))}{/each}
				</ul>
			{/if}
			<ul class="around">
				{#each around as { href, name, Icon } (href)}
					{@render entry(href, name, Icon, page.url.pathname === href)}
				{/each}
			</ul>
		</nav>
		{#if current.station}<div class="top">{@render stations()}</div>{/if}
		<main id="content" tabindex="-1">
			{#if live.stale}
				<p class="stale" role="status">
					Connexion au serveur perdue. Les informations affichées peuvent être périmées.
				</p>
			{/if}
			{@render children()}
		</main>
		{#if current.station}<div class="bar"><Player /></div>{/if}
		<nav class="tabbar" aria-label="Principale">
			<ul>
				{#if current.station}
					{#each mine.filter((entry) => entry.main) as { href, name, Icon } (href)}
						{@render entry(own(href), name, Icon, here(href))}
					{/each}
					<li>
						<button class={{ on: elsewhere }} aria-haspopup="dialog" onclick={() => (more = true)}>
							<Ellipsis aria-hidden="true" /><span>Plus</span>
						</button>
					</li>
				{:else}
					{#each around as { href, name, Icon } (href)}
						{@render entry(href, name, Icon, page.url.pathname === href)}
					{/each}
				{/if}
			</ul>
		</nav>
	</div>
	{#if more}
		<Dialog title="Plus" onclose={() => (more = false)}>
			<ul class="more">
				{#each mine.filter((entry) => !entry.main) as { href, name, Icon } (href)}
					{@render entry(own(href), name, Icon, here(href))}
				{/each}
			</ul>
			<ul class="more">
				{#each around as { href, name, Icon } (href)}
					{@render entry(href, name, Icon, page.url.pathname === href)}
				{/each}
			</ul>
		</Dialog>
	{/if}
{/if}

{#snippet entry(href: string, name: string, Icon: Component<{ 'aria-hidden': 'true' }>, open: boolean)}
	<li>
		<a {href} aria-current={open ? 'page' : undefined}><Icon aria-hidden="true" /><span>{name}</span></a>
	</li>
{/snippet}

{#snippet stations()}
	<select
		class="input"
		aria-label="Station"
		value={String(current.station?.id)}
		onchange={(event) => change(event.currentTarget.value)}
	>
		{#each session.teams.filter((team) => team.stations.length) as team (team.id)}
			<optgroup label={team.name}>
				{#each team.stations as { id, name } (id)}<option value={String(id)}>{name}</option>{/each}
			</optgroup>
		{/each}
	</select>
{/snippet}

<div class="toasts" aria-live="polite">
	{#each toasts as { id, text, bad } (id)}
		<button class={{ bad }} onclick={() => dismiss(id)}>{text}</button>
	{/each}
</div>

<style>
	.app {
		display: grid;
		grid-template: 1fr auto / 14rem 1fr;
		height: 100dvh;
	}
	.skip {
		position: absolute;
		z-index: 20;
		top: 0.5rem;
		left: 0.5rem;
		padding: 0.5rem 0.9rem;
		border-radius: 8px;
		background: var(--ink);
		color: var(--page);
	}
	.skip:not(:focus) {
		clip-path: inset(50%);
	}
	/* Everything in the column starts at the same distance from the edge: logo, icons, names. */
	.side {
		display: flex;
		flex-direction: column;
		gap: 1.1rem;
		padding: 1.1rem 0.75rem 0.75rem;
		border-right: 1px solid var(--line);
		overflow-y: auto;
	}
	.top,
	.tabbar {
		display: none;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding-inline: 0.45rem;
		font-size: 1.1rem;
		font-weight: 650;
		letter-spacing: -0.01em;
		text-decoration: none;
	}
	ul {
		display: grid;
		gap: 0.15rem;
	}
	li :is(a, button) {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		width: 100%;
		min-height: var(--control);
		padding: 0.3rem 0.65rem;
		border: 0;
		border-radius: 8px;
		background: none;
		color: var(--ink-2);
		line-height: 1.3;
		text-decoration: none;
		cursor: pointer;
	}
	li :is(a, button):hover {
		background: var(--sunken);
		color: var(--ink);
	}
	li a[aria-current],
	li .on {
		background: var(--accent-wash);
		color: var(--ink);
		font-weight: 600;
	}
	li :is(a[aria-current], .on) :global(.lucide) {
		color: var(--accent);
	}
	.around {
		margin-top: auto;
	}
	.more + .more {
		margin-top: 0.6rem;
		padding-top: 0.6rem;
		border-top: 1px solid var(--line);
	}
	main {
		overflow-y: auto;
		padding: 1.5rem clamp(1rem, 3vw, 2.2rem) 2.5rem;
	}
	main:focus {
		outline: none;
	}
	.bar {
		grid-column: 1 / -1;
		min-width: 0;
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
		color: var(--critical-ink);
	}
	@media (max-width: 48rem) {
		.app {
			grid-template: auto 1fr auto auto / minmax(0, 1fr);
		}
		.side {
			display: none;
		}
		.top {
			display: block;
			grid-row: 1;
			padding: 0.6rem 1rem;
			border-bottom: 1px solid var(--line);
		}
		main {
			grid-row: 2;
			padding: 1.1rem 1rem 1.6rem;
		}
		.bar {
			grid-row: 3;
		}
		.tabbar {
			display: block;
			grid-row: 4;
			padding: 0.3rem 0.4rem calc(0.3rem + env(safe-area-inset-bottom));
			border-top: 1px solid var(--line);
			background: var(--surface);
		}
		.tabbar ul {
			grid-auto-columns: minmax(0, 1fr);
			grid-auto-flow: column;
		}
		.tabbar li :is(a, button) {
			flex-direction: column;
			justify-content: center;
			gap: 0.2rem;
			min-height: 3rem;
			padding: 0.3rem 0;
			font-size: 0.72rem;
			letter-spacing: -0.01em;
		}
		.toasts {
			inset: auto 1rem calc(9rem + env(safe-area-inset-bottom)) 1rem;
		}
	}
</style>
