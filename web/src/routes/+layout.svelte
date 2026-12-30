<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import '../app.css';
	import { afterNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import CircleUser from '@lucide/svelte/icons/circle-user';
	import Play from '@lucide/svelte/icons/play';
	import Square from '@lucide/svelte/icons/square';
	import type { Session } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import Cover from '#lib/components/Cover.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Player from '#lib/components/Player.svelte';
	import Welcome from '#lib/components/Welcome.svelte';
	import { listening } from '#lib/listening.svelte.ts';
	import { live } from '#lib/live.svelte.ts';
	import { session, signedIn } from '#lib/session.svelte.ts';
	import { current, own } from '#lib/station.svelte.ts';
	import { dismiss, toasts } from '#lib/toast.svelte.ts';
	import { untrack } from 'svelte';

	let { children } = $props();
	let unreachable = $state('');

	/** `main`: it has its place in the bar at the bottom of a phone. The others are behind « Plus ». */
	const pages = [
		{ href: '', name: 'Antenne', main: true },
		{ href: '/schedule', name: 'Planning', main: true },
		{ href: '/clocks', name: 'Clocks' },
		{ href: '/playlists', name: 'Playlists' },
		{ href: '/library', name: 'Bibliothèque', main: true },
		{ href: '/podcasts', name: 'Podcasts' },
		{ href: '/statistics', name: 'Statistiques', main: true },
		{ href: '/settings', name: 'Réglages', managed: true }
	];
	const mine = $derived(pages.filter((entry) => current.managed || !entry.managed));

	const everywhere = [
		{ href: '/teams', name: 'Équipes et stations' },
		{ href: '/server', name: 'Serveur', server: true },
		{ href: '/account', name: 'Mon compte' }
	];
	const around = $derived(everywhere.filter((entry) => session.user?.is_admin || !entry.server));

	let account = $state<HTMLElement>();
	let more = $state(false);
	afterNavigate(() => {
		more = false;
		account?.hidePopover();
	});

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

	const running = $derived(live.now?.engine.state === 'running');
	const hearing = $derived(listening.playing && !listening.track);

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
	<header class="menu">
		<a class="brand" href="/" translate="no">Fadrcast</a>
		{#if current.station}
			<label class="station">
				<Cover cover={null} />
				<select
					aria-label="Station"
					value={String(current.station.id)}
					onchange={(event) => change(event.currentTarget.value)}
				>
					{#each session.teams.filter((team) => team.stations.length) as team (team.id)}
						<optgroup label={team.name}>
							{#each team.stations as { id, name } (id)}<option value={String(id)}>{name}</option>{/each}
						</optgroup>
					{/each}
				</select>
				<ChevronDown aria-hidden="true" />
			</label>
		{/if}
		<nav class="pages" aria-label="Principale">
			<ul>
				{#if current.station}
					{#each mine as { href, name } (href)}{@render entry(own(href), name, here(href))}{/each}
				{:else}
					{#each around as { href, name } (href)}{@render entry(
							href,
							name,
							page.url.pathname === href
						)}{/each}
				{/if}
			</ul>
		</nav>
		{#if current.station}
			<button
				class="button listen"
				disabled={!running && !hearing}
				onclick={() => (hearing ? listening.stop() : listening.station())}
			>
				{#if hearing}<Square aria-hidden="true" /> Arrêter{:else}<Play aria-hidden="true" /> Écouter{/if}
			</button>
			<button
				class="button button--quiet button--icon who"
				popovertarget="account"
				aria-label="Compte et stations"
				title="Compte et stations"
			>
				<CircleUser aria-hidden="true" />
			</button>
			<div class="account" id="account" popover bind:this={account}>
				<ul>
					{#each around as { href, name } (href)}{@render entry(
							href,
							name,
							page.url.pathname === href
						)}{/each}
				</ul>
			</div>
		{/if}
	</header>
	<main id="content" tabindex="-1">
		{#if live.stale}
			<p class="stale" role="status">
				Connexion au serveur perdue. Les informations affichées peuvent être périmées.
			</p>
		{/if}
		{@render children()}
	</main>
	<div class="bottom">
		{#if current.station && (listening.playing || listening.track)}<Player />{/if}
		<nav class="tabbar" aria-label="Principale">
			<ul>
				{#if current.station}
					{#each mine.filter((entry) => entry.main) as { href, name } (href)}
						{@render entry(own(href), name, here(href))}
					{/each}
					<li>
						<button
							data-name="Plus"
							class={{ on: elsewhere }}
							aria-haspopup="dialog"
							onclick={() => (more = true)}
						>
							Plus
						</button>
					</li>
				{:else}
					{#each around as { href, name } (href)}
						{@render entry(href, name, page.url.pathname === href)}
					{/each}
				{/if}
			</ul>
		</nav>
	</div>
	{#if more}
		<Dialog title="Plus" onclose={() => (more = false)}>
			<ul class="more">
				{#each mine.filter((entry) => !entry.main) as { href, name } (href)}
					{@render entry(own(href), name, here(href))}
				{/each}
			</ul>
			<ul class="more">
				{#each around as { href, name } (href)}
					{@render entry(href, name, page.url.pathname === href)}
				{/each}
			</ul>
		</Dialog>
	{/if}
{/if}

{#snippet entry(href: string, name: string, open: boolean)}
	<li><a {href} data-name={name} aria-current={open ? 'page' : undefined}>{name}</a></li>
{/snippet}

<div class="toasts" aria-live="polite">
	{#each toasts as { id, text, bad } (id)}
		<button class={{ bad }} onclick={() => dismiss(id)}>{text}</button>
	{/each}
</div>

<style>
	.skip {
		position: absolute;
		z-index: 20;
		top: 0.5rem;
		left: 0.5rem;
		padding: 0.5rem 0.9rem;
		border-radius: var(--radius);
		background: var(--ink);
		color: var(--page);
	}
	.skip:not(:focus) {
		clip-path: inset(50%);
	}
	.menu {
		position: sticky;
		z-index: 5;
		top: 0;
		display: flex;
		align-items: center;
		gap: 0.6rem 1.4rem;
		min-height: var(--menu);
		padding-inline: var(--gutter);
		background: var(--page);
	}
	.brand {
		font-size: 1.35rem;
		font-weight: 800;
		font-stretch: 118%;
		letter-spacing: -0.02em;
		text-decoration: none;
	}
	/* The whole of it opens the list. */
	.station {
		position: relative;
		display: flex;
		align-items: center;
		min-width: 0;
		height: var(--control);
		border-radius: var(--radius);
		background: var(--sunken);
	}
	.station > :global(:is(img, span)) {
		position: absolute;
		left: 0.3rem;
		width: calc(var(--control) - 0.6rem);
		border-radius: 3px;
		pointer-events: none;
	}
	.station > :global(.lucide) {
		position: absolute;
		right: 0.55rem;
		pointer-events: none;
	}
	.station select {
		width: 100%;
		max-width: 16rem;
		height: 100%;
		padding: 0 2.1rem 0 calc(var(--control) + 0.25rem);
		border: 0;
		border-radius: inherit;
		background: none;
		font-weight: 600;
		text-overflow: ellipsis;
		appearance: none;
		cursor: pointer;
	}
	/* The list itself is drawn by the browser, on the colours of the field. */
	.station :is(option, optgroup) {
		background: var(--surface);
	}
	ul {
		display: grid;
		gap: 0.15rem;
	}
	li :is(a, button) {
		display: flex;
		align-items: center;
		width: 100%;
		min-height: var(--control);
		padding: 0.3rem 0.65rem;
		border: 0;
		border-radius: var(--radius);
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
		font-weight: 700;
	}
	.pages {
		margin-left: auto;
	}
	.pages ul {
		display: flex;
		gap: clamp(0.75rem, 1.5vw, 1.35rem);
	}
	.pages a {
		height: var(--menu);
		padding: 0;
		border-radius: 0;
		font-stretch: 92%;
		white-space: nowrap;
	}
	/* As wide as in bold, so that the others stay where they are. */
	:is(.pages, .tabbar) :is(a, button) {
		flex-direction: column;
		justify-content: center;
		align-items: stretch;
		text-align: center;
	}
	:is(.pages, .tabbar) :is(a, button)::after {
		content: attr(data-name) / '';
		height: 0;
		overflow: hidden;
		font-weight: 700;
		visibility: hidden;
	}
	.pages a:hover {
		background: none;
	}
	.pages a[aria-current] {
		background: none;
		box-shadow: inset 0 -4px var(--accent);
	}
	/* As wide with either word. */
	.listen {
		min-width: 7.2rem;
		border-color: var(--ink);
	}
	.listen :global(.lucide) {
		fill: currentColor;
	}
	/* The drawing, not the square around it, is on the edge of the page. */
	.who {
		margin-inline: -0.9rem calc((1.15rem - var(--control)) / 2);
	}
	.account {
		position: fixed;
		inset: calc(var(--menu) - 0.4rem) max(2.5rem, (100vw - 90rem) / 2) auto auto;
		margin: 0;
		padding: 0.4rem;
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
		box-shadow: 0 10px 30px rgb(0 0 0 / 0.18);
	}
	.account ul {
		min-width: 12rem;
	}
	/* The words, not the room around them, are level with the title. */
	.more {
		margin-inline: -0.65rem;
	}
	.more + .more {
		margin-top: 0.6rem;
		padding-top: 0.6rem;
		border-top: 1px solid var(--line);
	}
	main {
		min-height: calc(100dvh - var(--menu));
	}
	main:focus {
		outline: none;
	}
	.stale {
		padding: 0.6rem var(--gutter);
		background: var(--critical-wash);
		color: var(--critical);
	}
	.bottom {
		position: sticky;
		z-index: 5;
		bottom: 0;
	}
	.tabbar {
		display: none;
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
		border-radius: var(--radius);
		background: var(--ink);
		color: var(--page);
		text-align: left;
		cursor: pointer;
	}
	.toasts .bad {
		background: var(--critical);
		color: var(--critical-ink);
	}
	/* No room for everything on a line: the pages have theirs. */
	@media (min-width: 48.01rem) and (max-width: 78rem) {
		:global(:root) {
			--menu: 6.2rem;
		}
		.menu {
			flex-wrap: wrap;
			align-content: space-between;
			padding-top: 0.6rem;
		}
		.pages {
			order: 1;
			width: 100%;
			margin: 0;
		}
		.pages ul {
			gap: 1.35rem;
		}
		.pages a {
			height: 2.6rem;
		}
		.menu > :is(.listen, .station:last-of-type + .who) {
			margin-left: auto;
		}
		.account {
			top: 3.2rem;
		}
	}
	@media (max-width: 48rem) {
		.menu {
			gap: 0.7rem;
		}
		.station {
			flex: 1;
		}
		.station select {
			max-width: none;
		}
		.menu > .station ~ .pages,
		.brand:has(+ .station),
		.pages,
		.who {
			display: none;
		}
		.tabbar {
			display: block;
			padding-bottom: env(safe-area-inset-bottom);
			border-top: 1px solid var(--line);
			background: var(--page);
		}
		.tabbar ul {
			display: flex;
			gap: 0;
		}
		/* As much room around each word, whatever its length. */
		.tabbar li {
			flex: auto;
		}
		.tabbar li :is(a, button) {
			justify-content: center;
			min-height: 3.5rem;
			padding: 0;
			border-radius: 0;
			font-size: 0.87rem;
			font-stretch: 78%;
			text-align: center;
		}
		.tabbar li :is(a[aria-current], .on) {
			background: none;
			box-shadow: inset 0 4px var(--accent);
		}
		.toasts {
			inset: auto 1rem calc(8.6rem + env(safe-area-inset-bottom)) 1rem;
		}
	}
</style>
