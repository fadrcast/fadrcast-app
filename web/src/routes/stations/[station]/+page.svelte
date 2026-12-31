<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { Play } from '#lib/api.ts';
	import { call, get, type Page } from '#lib/client.ts';
	import { colour } from '#lib/clocks.ts';
	import Cover from '#lib/components/Cover.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Timeline from '#lib/components/Timeline.svelte';
	import Today from '#lib/components/Today.svelte';
	import Upcoming from '#lib/components/Upcoming.svelte';
	import { clock, hour, kind } from '#lib/format.ts';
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
	/** When something else starts. Nobody knows during a live. */
	const until = $derived(
		!onAir || onAir.kind === 'live'
			? null
			: (now?.upcoming.find((item) => item.at !== null)?.at ??
					(duration ? onAir.started_at + duration : null))
	);
	const running = $derived(now?.engine.state === 'running');
	const states = {
		running: 'À l’antenne',
		starting: 'La radio démarre',
		stopped: 'Hors antenne',
		error: 'Flux coupé'
	};

	const playId = $derived(onAir?.id);
	$effect(() => {
		void playId;
		get<Page<Play>>(own('/history'))
			.then((page) => (history = page.data.filter((play) => play.ended_at)))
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

{#if now}
	<Timeline {now} time={live.time} {history} {until} />
{/if}

<div class="page">
	{#if now}
		<p class="sr-only" role="status">{states[now.engine.state]}</p>
		{#if now.engine.message}
			<div class="problem" role="alert">
				<Icon name="warning" />
				<div>
					<p>Le flux est coupé. Fadrcast réessaie tout seul.</p>
					<p class="detail">{now.engine.message}</p>
				</div>
			</div>
		{:else if now.engine.silent}
			<div class="problem" role="alert">
				<Icon name="warning" />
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

		<div class="halves">
			<section class="on-air" aria-label="À l’antenne">
				<div class="cover"><Cover cover={onAir?.cover} size="large" /></div>
				<div class="what">
					<h1>{onAir?.title ?? (running ? 'Le premier morceau arrive' : states[now.engine.state])}</h1>
					{#if onAir}
						{#if onAir.artist}<p class="artist">{onAir.artist}</p>{/if}
						<p class="soft">
							{kind(onAir.kind)}{#if onAir.interruption}, interruption {onAir.interruption}{:else if onAir.playlist},
								playlist {onAir.playlist}{/if}
						</p>
					{/if}
					{#if now.clock}
						<p class="soft">
							<span class="dot" style:background={colour(now.clock.color)}></span>
							Clock {now.clock.name}, {now.clock.ends_at === null
								? 'hors créneau'
								: `jusqu’à ${hour(now.clock.ends_at % 1440)}`}
						</p>
					{:else}
						<p class="soft">Aucun créneau en cours, toute la musique passe au hasard.</p>
					{/if}
					{#if until !== null}
						<p class="left"><b>{clock(until - live.time)}</b> avant la suite</p>
					{:else if onAir}
						<p class="left">Depuis <b>{clock(elapsed)}</b></p>
					{/if}
				</div>
				<div class="row">
					{#if onAir && onAir.kind !== 'live'}
						<button class="button button--primary" disabled={busy || !running} onclick={() => engine('skip')}>
							<Icon name="skip_next" /> Passer au suivant
						</button>
					{/if}
					{#if current.managed}
						{#if now.engine.state === 'stopped'}
							<button class="button button--primary" disabled={busy} onclick={() => engine('start')}>
								<Icon name="cell_tower" /> Mettre à l’antenne
							</button>
						{:else}
							<button class="button button--danger" disabled={busy} onclick={() => (confirming = true)}>
								<Icon name="stop_circle" /> Couper l’antenne
							</button>
						{/if}
					{/if}
				</div>
			</section>

			<Upcoming {now} {running} live={onAir?.kind === 'live'} />
		</div>

		<Today timezone={now.station.timezone} time={live.time} listeners={now.listeners} />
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
			<button class="button" onclick={() => (confirming = false)}><Icon name="close" /> Annuler</button>
			<button class="button button--destroy" onclick={() => engine('stop')}>
				<Icon name="stop_circle" /> Couper l’antenne
			</button>
		</div>
	</Dialog>
{/if}

<style>
	.problem {
		display: flex;
		gap: 0.7rem;
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--critical-wash);
		color: var(--critical);
	}
	.problem :global(.icon) {
		margin-top: calc((1lh - var(--icon)) / 2);
	}
	.problem div {
		min-width: 0;
	}
	.detail {
		overflow-wrap: anywhere;
		font-size: 0.87rem;
	}
	.page {
		padding-top: 2.2rem;
	}
	.halves {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: var(--gap);
	}
	.on-air {
		display: grid;
		grid-template-columns: minmax(6.5rem, 13rem) minmax(0, 1fr);
		grid-template-rows: auto 1fr;
		gap: 1rem 1.6rem;
		align-content: start;
	}
	.cover {
		grid-row: 1 / 3;
	}
	h1 {
		margin-bottom: 0.45rem;
		font-size: 2.3rem;
		line-height: 1.08;
	}
	.artist {
		margin-bottom: 0.3rem;
		font-size: 1.2rem;
	}
	.soft {
		color: var(--ink-2);
	}
	.left {
		margin-top: 0.7rem;
	}
	.left b {
		font-size: 1.2rem;
		font-weight: 750;
		font-variant-numeric: tabular-nums;
	}
	.row {
		align-self: start;
	}
	@media (max-width: 64rem) {
		.halves {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (max-width: 48rem) {
		.page {
			padding-top: 1.3rem;
		}
		h1 {
			font-size: 1.55rem;
		}
		.on-air {
			grid-template-columns: 6.5rem minmax(0, 1fr);
			gap: 1rem;
		}
		.cover {
			grid-row: 1;
		}
		.row {
			grid-column: 1 / -1;
		}
		.row .button {
			flex: 1;
		}
	}
</style>
