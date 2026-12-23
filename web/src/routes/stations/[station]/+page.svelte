<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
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
				<span class={['state', { on: running, bad: now.engine.state === 'error' }]}>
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
			<p class="problem" role="alert">
				Le flux est coupé : {now.engine.message}. Fadrcast réessaie tout seul.
			</p>
		{:else if now.engine.silent}
			<p class="problem" role="alert">
				On n’entend plus rien sur le flux.
				{#if onAir?.kind === 'live'}
					Vérifie le micro ou le logiciel de la personne en direct.
				{:else}
					Fadrcast passe au morceau suivant.
				{/if}
			</p>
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
							{#if now.next}<p>
									<span class="muted">Ensuite :</span>
									{now.next.kind === 'music' ? '' : `${kind(now.next.kind)} : `}{named(now.next)}
								</p>{/if}
							{#if onAir.kind !== 'live'}
								<button class="button" disabled={busy || !running} onclick={() => engine('skip')}>
									Passer au suivant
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
				<p class="muted">En ce moment</p>
				<strong>{now.listeners.toLocaleString('fr-FR')}</strong>
				<p>{now.listeners < 2 ? 'auditeur connecté' : 'auditeurs connectés'}</p>
				<p class="slot">
					<span class="muted">Planning :</span>
					{#if now.clock}
						<span class="clock" style:background={colour(now.clock.color)}></span>
						« {now.clock.name} »{now.clock.ends_at === null
							? ', aucun créneau en cours.'
							: ` jusqu’à ${hour(now.clock.ends_at % 1440)}`}
					{:else}
						aucun créneau en cours, toute la musique passe au hasard.
					{/if}
				</p>
				{#if now.interruption}
					<p>
						<span class="muted">Prochaine interruption :</span>
						«&nbsp;{now.interruption.name}&nbsp;», {at(
							now.interruption.at,
							now.station.timezone,
							now.interruption.at - live.time > 43_200 ? { weekday: 'long' } : {}
						)}
					</p>
				{/if}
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
							<span>{named(play)}</span>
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
			<button class="button button--primary" onclick={() => engine('stop')}>Couper l’antenne</button>
		</div>
	</Dialog>
{/if}

<style>
	.state {
		padding: 0.2rem 0.7rem;
		border: 1px solid var(--line-strong);
		border-radius: 99px;
		color: var(--ink-2);
		font-weight: 550;
	}
	.state.on {
		border-color: transparent;
		background: var(--accent);
		color: var(--accent-ink);
	}
	.state.bad,
	.problem {
		border-color: transparent;
		background: var(--critical-wash);
		color: var(--critical);
	}
	.problem {
		padding: 0.7rem 1rem;
		border-radius: 8px;
	}
	.grid {
		display: grid;
		grid-template-columns: 2fr minmax(15rem, 1fr);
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
	.figure strong {
		display: block;
		font-size: 3.4rem;
		font-weight: 600;
		line-height: 1.1;
		letter-spacing: -0.03em;
	}
	.slot {
		margin-top: 1.1rem;
		padding-top: 0.8rem;
		border-top: 1px solid var(--line);
	}
	.clock {
		display: inline-block;
		width: 0.7rem;
		height: 0.7rem;
		border-radius: 50%;
	}
	.history {
		margin-top: 0.5rem;
	}
	.history li {
		display: flex;
		align-items: baseline;
		gap: 0.9rem;
		padding: 0.4rem 0;
	}
	.history li + li {
		border-top: 1px solid var(--line);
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
