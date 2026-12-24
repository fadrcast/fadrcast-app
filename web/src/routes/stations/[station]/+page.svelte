<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import SkipForward from '@lucide/svelte/icons/skip-forward';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
	import type { Play } from '#lib/api.ts';
	import { call, get, type Page } from '#lib/client.ts';
	import { colour } from '#lib/clocks.ts';
	import Cover from '#lib/components/Cover.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import { at, clock, hour, kind, named } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { current, own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let history = $state<Play[]>([]);
	let confirming = $state(false);
	let busy = $state(false);

	const now = $derived(live.now);
	const onAir = $derived(now?.on_air ?? null);
	const elapsed = $derived(onAir ? Math.max(0, live.time - onAir.started_at) : 0);
	const duration = $derived((onAir?.duration_ms ?? 0) / 1000);
	const running = $derived(now?.engine.state === 'running');
	const states = {
		running: 'À l’antenne',
		starting: 'Démarrage…',
		stopped: 'Hors antenne',
		error: 'Flux coupé'
	};

	const playId = $derived(onAir?.id);
	$effect(() => {
		void playId;
		get<Page<Play>>(own('/history'))
			.then((page) => (history = page.data.filter((play) => play.ended_at).slice(0, 12)))
			.catch(() => {});
	});

	async function engine(action: 'start' | 'stop' | 'skip') {
		busy = true;
		confirming = false;
		await attempt(() => call('POST', own(`/engine/${action}`)));
		busy = false;
	}
</script>

<svelte:head><title>Antenne · Fadrcast</title></svelte:head>

<div class="page">
	{#if now}
		<header class="page-head">
			<h1>{now.station.name}</h1>
			<div class="row">
				<span class={['state', { on: running, bad: now.engine.state === 'error' }]} role="status">
					{states[now.engine.state]}
				</span>
				{#if current.managed}
					{#if now.engine.state === 'stopped'}
						<button class="button button--primary" disabled={busy} onclick={() => engine('start')}>
							Mettre à l’antenne
						</button>
					{:else}
						<button class="button button--danger" disabled={busy} onclick={() => (confirming = true)}>
							Couper l’antenne
						</button>
					{/if}
				{/if}
			</div>
		</header>

		{#if now.engine.message}
			<div class="problem" role="alert">
				<TriangleAlert aria-hidden="true" />
				<div>
					<p>Le flux est coupé. Fadrcast réessaie tout seul.</p>
					<p class="detail">{now.engine.message}</p>
				</div>
			</div>
		{:else if now.engine.silent}
			<div class="problem" role="alert">
				<TriangleAlert aria-hidden="true" />
				<p>
					On n’entend plus rien sur le flux.
					{#if onAir?.kind === 'live'}
						Vérifie le micro ou le logiciel de la personne en direct.
					{:else}
						Fadrcast passe au morceau suivant.
					{/if}
				</p>
			</div>
		{/if}

		<div class="grid">
			<section class="card on-air" aria-label="À l’antenne">
				<div class="cover"><Cover cover={onAir?.cover} size="large" /></div>
				<div class="what">
					{#if onAir}
						<p class="muted">
							{kind(onAir.kind)}{#if onAir.interruption ?? onAir.playlist}&nbsp;· {onAir.interruption ??
									onAir.playlist}{/if}
						</p>
						<h2>{onAir.title}</h2>
						{#if onAir.artist}<p class="artist">{onAir.artist}</p>{/if}
						{#if duration}
							<div class="progress" aria-hidden="true">
								<div style:width="{Math.min(100, (elapsed / duration) * 100)}%"></div>
							</div>
							<div class="times muted"><span>{clock(elapsed)}</span><span>{clock(duration)}</span></div>
						{:else}
							<p class="muted">Depuis {clock(elapsed)}</p>
						{/if}
						<div class="foot">
							{#if now.next}<p class="next">
									<span class="muted">Ensuite :</span>
									{now.next.kind === 'music' ? '' : `${kind(now.next.kind)} : `}{named(now.next)}
								</p>{/if}
							{#if onAir.kind !== 'live'}
								<button class="button" disabled={busy || !running} onclick={() => engine('skip')}>
									<SkipForward aria-hidden="true" /> Passer au suivant
								</button>
							{/if}
						</div>
					{:else}
						<p class="empty">
							{running ? 'Le premier morceau arrive.' : 'Rien n’est diffusé pour le moment.'}
						</p>
					{/if}
				</div>
			</section>

			<section class="card figure" aria-label="Auditeurs">
				<h2>En ce moment</h2>
				<p class="count">
					<strong>{now.listeners.toLocaleString('fr-FR')}</strong>
					{now.listeners < 2 ? 'auditeur connecté' : 'auditeurs connectés'}
				</p>
				<dl>
					<dt>Planning</dt>
					<dd>
						{#if now.clock}
							<span class="dot" style:background={colour(now.clock.color)}></span>
							{now.clock.name}
							<span class="muted">
								{now.clock.ends_at === null ? 'hors créneau' : `jusqu’à ${hour(now.clock.ends_at % 1440)}`}
							</span>
						{:else}
							Aucun créneau en cours, toute la musique passe au hasard.
						{/if}
					</dd>
					{#if now.interruption}
						<dt>Prochaine interruption</dt>
						<dd>
							{now.interruption.name}
							<span class="muted">
								{at(
									now.interruption.at,
									now.station.timezone,
									now.interruption.at - live.time > 43_200 ? { weekday: 'long' } : {}
								)}
							</span>
						</dd>
					{/if}
				</dl>
			</section>
		</div>

		<section class="card">
			<div class="page-head">
				<h2>Déjà passés</h2>
				<a href={own('/history')}>Tout l’historique</a>
			</div>
			{#if history.length}
				<ol class="history">
					{#each history as play (play.id)}
						<li>
							<time class="muted">{at(play.started_at, now.station.timezone)}</time>
							<span class="title">{named(play)}</span>
							{#if play.kind !== 'music'}<span class="tag">{kind(play.kind)}</span>{/if}
						</li>
					{/each}
				</ol>
			{:else}
				<p class="empty">L’historique se remplit dès la première diffusion.</p>
			{/if}
		</section>
	{:else}
		<p class="empty">Connexion au serveur…</p>
	{/if}
</div>

{#if confirming && now}
	<Dialog title="Couper l’antenne ?" onclose={() => (confirming = false)}>
		<p>
			{now.listeners
				? `Le flux s’arrête tout de suite pour ${now.listeners < 2 ? 'la personne qui écoute' : `les ${now.listeners} personnes qui écoutent`}.`
				: 'Personne n’écoute en ce moment. Le flux s’arrête tout de suite.'}
		</p>
		<div class="row end">
			<button class="button" onclick={() => (confirming = false)}>Annuler</button>
			<button class="button button--destroy" onclick={() => engine('stop')}>Couper l’antenne</button>
		</div>
	</Dialog>
{/if}

<style>
	/* A state, not a button: a dot and a word. */
	.state {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		margin-right: 0.4rem;
		color: var(--ink-2);
		font-weight: 550;
	}
	.state::before {
		content: '';
		width: 0.6rem;
		height: 0.6rem;
		border-radius: 50%;
		background: var(--ink-3);
	}
	.state.on {
		color: var(--ink);
	}
	.state.on::before {
		background: var(--accent);
		box-shadow: 0 0 0 4px var(--accent-wash);
	}
	.state.bad {
		color: var(--critical);
	}
	.state.bad::before {
		background: var(--critical);
	}
	.problem {
		display: flex;
		gap: 0.7rem;
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--critical-wash);
		color: var(--critical);
	}
	.problem :global(.lucide) {
		margin-top: calc((1lh - 1.15rem) / 2);
	}
	.problem div {
		min-width: 0;
	}
	.detail {
		overflow-wrap: anywhere;
		font-size: 0.87rem;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 2fr) minmax(16rem, 1fr);
		gap: 1.1rem;
	}
	.on-air {
		display: flex;
		align-items: center;
		gap: 1.5rem;
		padding: 1.5rem;
	}
	.cover {
		flex: none;
		width: clamp(5rem, 16vw, 12rem);
	}
	.what {
		display: grid;
		flex: 1;
		gap: 0.35rem;
		min-width: 0;
	}
	.on-air h2 {
		font-size: clamp(1.5rem, 3.2vw, 2.2rem);
		line-height: 1.15;
		letter-spacing: -0.025em;
		text-wrap: balance;
	}
	.artist {
		font-size: 1.1rem;
		color: var(--ink-2);
	}
	.progress {
		height: 6px;
		margin-top: 1rem;
		border-radius: 3px;
		background: var(--accent-wash);
	}
	.progress div {
		height: 100%;
		border-radius: 3px;
		background: var(--accent);
		transition: width 0.5s linear;
	}
	.times {
		display: flex;
		justify-content: space-between;
		font-size: 0.87rem;
		font-variant-numeric: tabular-nums;
	}
	.foot {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.7rem;
		margin-top: 0.8rem;
	}
	.next {
		flex: 1 1 12rem;
		min-width: 0;
	}
	.count {
		margin-top: 0.3rem;
	}
	.count strong {
		display: block;
		font-size: 3.2rem;
		font-weight: 600;
		line-height: 1.1;
		letter-spacing: -0.03em;
		font-variant-numeric: tabular-nums;
	}
	dl {
		margin: 1rem 0 0;
	}
	dt {
		padding-top: 0.6rem;
		border-top: 1px solid var(--line);
		color: var(--ink-3);
		font-size: 0.87rem;
	}
	dd {
		margin: 0;
	}
	dd + dt {
		margin-top: 0.6rem;
	}
	.empty {
		padding: 1rem 0;
		text-align: left;
	}
	.history li {
		display: flex;
		align-items: baseline;
		gap: 0.9rem;
		padding: 0.45rem 0;
		border-top: 1px solid var(--line);
	}
	.history li:last-child {
		padding-bottom: 0;
	}
	.history .title {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.history time {
		font-variant-numeric: tabular-nums;
	}
	.end {
		justify-content: flex-end;
		margin-top: 1.2rem;
	}
	@media (max-width: 40rem) {
		.on-air {
			align-items: start;
			gap: 1rem;
			padding: 1rem;
		}
	}
	@media (max-width: 60rem) {
		.grid {
			grid-template-columns: 1fr;
		}
	}
</style>
