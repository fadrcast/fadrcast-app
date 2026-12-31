<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import '../app.css';
	import { afterNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import Icon, { type IconName } from '#lib/components/Icon.svelte';
	import type { Session } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import Cover from '#lib/components/Cover.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Player from '#lib/components/Player.svelte';
	import ThemeChoice from '#lib/components/ThemeChoice.svelte';
	import VersionNotice from '#lib/components/VersionNotice.svelte';
	import Welcome from '#lib/components/Welcome.svelte';
	import { listening } from '#lib/listening.svelte.ts';
	import { live } from '#lib/live.svelte.ts';
	import { logout, session, signedIn } from '#lib/session.svelte.ts';
	import { current, own } from '#lib/station.svelte.ts';
	import { dismiss, toasts } from '#lib/toast.svelte.ts';
	import { untrack } from 'svelte';

	let { children } = $props();
	let unreachable = $state('');

	/** `main`: it has its place in the bar at the bottom of a phone. The others are behind « Plus ». */
	const pages = [
		{ href: '', name: 'Antenne', icon: 'cell_tower' as const, main: true },
		{ href: '/schedule', name: 'Planning', icon: 'calendar_month' as const, main: true },
		{ href: '/clocks', name: 'Clocks', icon: 'schedule' as const },
		{ href: '/playlists', name: 'Playlists', icon: 'queue_music' as const },
		{ href: '/library', name: 'Bibliothèque', icon: 'library_music' as const, main: true },
		{ href: '/podcasts', name: 'Podcasts', icon: 'podcasts' as const },
		{ href: '/statistics', name: 'Statistiques', icon: 'bar_chart' as const, main: true },
		{ href: '/settings', name: 'Réglages', icon: 'settings' as const, managed: true }
	];
	const mine = $derived(pages.filter((entry) => current.managed || !entry.managed));

	const everywhere = [
		{ href: '/teams', name: 'Équipes et stations', icon: 'groups' as const },
		{ href: '/server', name: 'Serveur', icon: 'dns' as const, server: true },
		{ href: '/account', name: 'Mon compte', icon: 'account_circle' as const }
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

	function signOut() {
		more = false;
		logout();
	}

	/** Same page, another station. */
	const change = (id: string) => goto(`/stations/${id}${section}`);
</script>

{#if unreachable}
	<main class="empty">
		<p>{unreachable}</p>
		<button class="button" onclick={load}><Icon name="refresh" /> Réessayer</button>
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
				<Icon name="keyboard_arrow_down" />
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
				{#if hearing}<Icon name="stop" /> Arrêter{:else}<Icon name="play_arrow" /> Écouter{/if}
			</button>
		{/if}
		<button
			class="button button--quiet button--icon who"
			popovertarget="account"
			aria-label="Compte"
			title="Compte"
		>
			<Icon name="account_circle" />
		</button>
		<div class="account" id="account" popover bind:this={account}>
			<!-- Without a station, the menu of the page already leads there. -->
			{@render person(!!current.station)}
		</div>
	</header>
	<main id="content" tabindex="-1">
		{#if live.stale}
			<p class="stale" role="status">
				<Icon name="cloud_off" />
				Connexion au serveur perdue. Les informations affichées peuvent être périmées.
			</p>
		{/if}
		{#if session.user.is_admin}<VersionNotice />{/if}
		{@render children()}
	</main>
	<footer><a href="/changelog">Fadrcast {session.version}</a></footer>
	<div class="bottom">
		{#if current.station && (listening.playing || listening.track)}<Player />{/if}
		<nav class="tabbar" aria-label="Principale">
			<ul>
				{#if current.station}
					{#each mine.filter((entry) => entry.main) as { href, name, icon } (href)}
						{@render entry(own(href), name, here(href), icon)}
					{/each}
					<li>
						<button
							data-name="Plus"
							class={{ on: elsewhere }}
							aria-haspopup="dialog"
							onclick={() => (more = true)}
						>
							<Icon name="more_horiz" />
							Plus
						</button>
					</li>
				{:else}
					{#each around as { href, name, icon } (href)}
						{@render entry(href, name, page.url.pathname === href, icon)}
					{/each}
				{/if}
			</ul>
		</nav>
	</div>
	{#if more}
		<Dialog title="Plus" onclose={() => (more = false)}>
			<ul class="more">
				{#each mine.filter((entry) => !entry.main) as { href, name, icon } (href)}
					{@render entry(own(href), name, here(href), icon)}
				{/each}
			</ul>
			<div class="more">{@render person(true)}</div>
		</Dialog>
	{/if}
{/if}

{#snippet person(links: boolean)}
	<p class="name">{session.user?.name}</p>
	{#if links}
		<ul>
			{#each around as { href, name, icon } (href)}
				{@render entry(href, name, page.url.pathname === href, icon)}
			{/each}
		</ul>
	{/if}
	<ThemeChoice />
	<ul>
		<li><button onclick={signOut}><Icon name="logout" />Se déconnecter</button></li>
	</ul>
{/snippet}

{#snippet entry(href: string, name: string, open: boolean, icon?: IconName)}
	<li>
		<a {href} data-name={name} aria-current={open ? 'page' : undefined}>
			{#if icon}<Icon name={icon} />{/if}{name}
		</a>
	</li>
{/snippet}

<div class="toasts" aria-live="polite">
	{#each toasts as { id, text, bad } (id)}
		<button class={{ bad }} onclick={() => dismiss(id)}>
			<Icon name={bad ? 'error' : 'check_circle'} />{text}
		</button>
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
	.station > :global(.icon) {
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
	li :global(.icon) {
		margin-right: 0.6rem;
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
	/* The drawing, not the square around it, is on the edge of the page. */
	.who {
		margin-right: calc((var(--icon) - var(--control)) / 2);
	}
	.listen + .who {
		margin-left: -0.9rem;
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
	.account {
		width: 17.5rem;
	}
	.name {
		margin: 0;
		padding: 0.35rem 0.65rem 0.6rem;
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	.name ~ :global(*) {
		margin-top: 0.4rem;
		padding-top: 0.4rem;
		border-top: 1px solid var(--line);
	}
	/* The words, not the room around them, are level with the title. */
	.more {
		margin-inline: -0.65rem;
	}
	div.more {
		margin-top: 0.6rem;
		padding-top: 0.25rem;
		border-top: 1px solid var(--line);
	}
	main {
		min-height: calc(100dvh - var(--menu) - var(--footer));
	}
	footer {
		display: flex;
		align-items: center;
		height: var(--footer);
		padding-inline: var(--gutter);
		color: var(--ink-3);
		font-size: 0.87rem;
	}
	footer a {
		color: inherit;
		text-decoration: none;
	}
	footer a:hover {
		color: var(--ink);
		text-decoration: underline;
	}
	main:focus {
		outline: none;
	}
	.stale {
		display: flex;
		align-items: center;
		gap: 0.5rem;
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
		display: flex;
		align-items: center;
		gap: 0.5rem;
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
		.menu > :is(.listen, .pages + .who) {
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
		.station ~ .who {
			display: none;
		}
		.pages + .who {
			margin-left: auto;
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
		.tabbar li :global(.icon) {
			align-self: center;
			margin: 0 0 0.15rem;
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
