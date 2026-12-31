<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { Simulation } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import Plays from '#lib/components/Plays.svelte';
	import ScheduleTabs from '#lib/components/ScheduleTabs.svelte';
	import { show } from '#lib/dates.ts';
	import { at, count, length } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let days = $state(1);
	let busy = $state(false);
	let simulation = $state.raw<Simulation>();
	/** Seconds it was asked for. */
	let asked = $state(0);
	let day = $state('');
	let only = $state(false);

	const timezone = $derived(live.now?.station.timezone ?? 'UTC');
	const dayOf = (unix: number) =>
		new Intl.DateTimeFormat('en-CA', { timeZone: timezone }).format(unix * 1000);
	const dates = $derived([...new Set(simulation?.plays.map((play) => dayOf(play.started_at)))]);
	const cut = $derived(new Set(simulation?.cuts.map((cut) => cut.play_id)));
	const plays = $derived(
		simulation?.plays.filter((play) => dayOf(play.started_at) === day && (!only || cut.has(play.id))) ?? []
	);

	async function run() {
		busy = true;
		await attempt(async () => {
			const answer = await get<Simulation>(own(`/simulation?days=${days}`));
			asked = days * 86_400;
			only = false;
			simulation = answer;
			day = dayOf(answer.plays[0]?.started_at ?? answer.starts_at);
		});
		busy = false;
	}

	const moment = (unix: number) => at(unix, timezone, { weekday: 'short' });
	/** The first ones: nobody reads forty times in a row. */
	const some = (times: number[]) => times.slice(0, 6).map(moment).join(', ') + (times.length > 6 ? '…' : '');

	const alerts = $derived.by(() => {
		if (!simulation) return [];
		const { silences, empty_interruptions, empty_steps, short_playlists, cuts } = simulation;
		const starts = new Map(simulation.plays.map((play) => [play.id, play.started_at]));
		const early = cuts.filter((cut) => cut.needs_filler);
		return [
			...silences.map(({ at, ends_at }) => ({
				title: `Aucun titre à diffuser pendant ${length((ends_at - at) * 1000)}`,
				detail: `À partir de ${moment(at)}. La radio jouerait n’importe quel fichier de la bibliothèque.`,
				href: own('/library')
			})),
			...empty_interruptions.map(({ name, times }) => ({
				title: `L’interruption « ${name} » n’a rien à diffuser, ${count(times.length, 'fois', 'fois')}`,
				detail: some(times),
				href: own('/schedule/interruptions')
			})),
			...empty_steps.map(({ clock_id, clock, playlist }) => ({
				title: `La clock « ${clock} » saute une étape`,
				detail: `Aucun fichier de la playlist « ${playlist} » ne peut passer.`,
				href: own(`/clocks/${clock_id}`)
			})),
			...short_playlists.map(({ playlist, eased, repeats }) => ({
				title: playlist ? `La playlist « ${playlist} » est trop courte` : 'Il manque de musique',
				detail: [
					eased ? `écarts de rotation raccourcis ${eased.toLocaleString('fr-FR')} fois` : '',
					repeats ? `même titre à moins d’une heure ${repeats.toLocaleString('fr-FR')} fois` : ''
				]
					.filter(Boolean)
					.join(', ')
					.replace(/^./, (first) => first.toUpperCase())
					.concat('.'),
				href: own('/playlists')
			})),
			...(early.length
				? [
						{
							title: `Il manque un comblage, ${count(early.length, 'fois', 'fois')}`,
							detail: `Un titre commence moins de 2 min avant d’être coupé : ${some(early.map((cut) => starts.get(cut.play_id) ?? 0))}.`,
							href: own('/library')
						}
					]
				: [])
		];
	});
</script>

<svelte:head><title>Simulation · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Planning</h1>
			<p class="muted">
				Ce qui passerait à partir de maintenant, avec les règles de l’antenne et sans rien y changer.
			</p>
		</div>
		<div class="row">
			<select class="input" bind:value={days} aria-label="Durée à simuler" disabled={busy}>
				<option value={1}>24 heures</option>
				<option value={7}>7 jours</option>
			</select>
			<button class="button button--primary" disabled={busy} onclick={run}>
				<Icon name="play_arrow" />
				{busy ? 'Un instant…' : 'Simuler'}
			</button>
		</div>
	</header>
	<ScheduleTabs />
	{#if simulation}
		<section class="card">
			<h2>À vérifier</h2>
			{#if alerts.length}
				<ul class="lines">
					{#each alerts as { title, detail, href }, index (index)}
						<li>
							<span class="grow"><a {href}>{title}</a><small class="muted">{detail}</small></span>
						</li>
					{/each}
				</ul>
			{:else}
				<p class="muted">Rien à signaler : chaque playlist, clock et interruption a de quoi diffuser.</p>
			{/if}
			{#if simulation.ends_at - simulation.starts_at < asked}
				<p class="muted note">
					La simulation s’arrête {moment(simulation.ends_at)} : la suite prendrait trop de temps à calculer.
				</p>
			{/if}
		</section>
		<section class="card">
			<h2>Déroulé</h2>
			<p class="muted">
				Un titre tiré au hasard ici sera souvent un autre à l’antenne. Les heures des interruptions, l’ordre
				des clocks et les règles sont les mêmes.
			</p>
			{#if dates.length > 1}
				<nav class="tabs" aria-label="Jour">
					{#each dates as date (date)}
						<button aria-current={date === day ? 'true' : undefined} onclick={() => (day = date)}>
							{show(date, { weekday: 'short', day: 'numeric' })}
						</button>
					{/each}
				</nav>
			{/if}
			{#if cut.size}
				<label class="check">
					<input type="checkbox" bind:checked={only} />
					<span>Seulement les titres coupés ({cut.size.toLocaleString('fr-FR')} au total)</span>
				</label>
			{/if}
			{#if plays.length}
				<Plays {plays} cuts={simulation.cuts} when={(unix) => at(unix, timezone, { second: '2-digit' })} />
			{:else}
				<p class="empty">{only ? 'Aucun titre coupé ce jour-là.' : 'Rien à diffuser.'}</p>
			{/if}
		</section>
	{:else}
		<p class="card empty">
			{busy
				? 'Calcul du programme : quelques secondes pour 24 heures, davantage pour 7 jours.'
				: 'Lance une simulation pour voir les titres, les interruptions et les comblages à venir, et ce qui manque.'}
		</p>
	{/if}
</div>

<style>
	/* On the same line as its button, whatever the width. */
	select {
		width: auto;
	}
	small {
		display: block;
		font-size: 0.87rem;
	}
	.note {
		margin-top: 0.8rem;
	}
	.check {
		margin: 0.8rem 0;
	}
	.tabs {
		margin-top: 0.6rem;
	}
</style>
