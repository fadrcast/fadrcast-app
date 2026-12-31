<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { ProgramNumbers, Programming, Slot, TrackNumbers } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import { colour, slotTime } from '#lib/clocks.ts';
	import { download } from '#lib/csv.ts';
	import { count, length, named } from '#lib/format.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	let { programming }: { programming: Programming } = $props();

	const FIRST = 20;
	type Sort = 'listeners' | 'plays' | 'difference';
	let sort = $state<Sort>('listeners');
	let everything = $state(false);
	let slots = $state<Slot[]>([]);
	attempt(async () => (slots = await get<Slot[]>(own('/slots'))));

	const decimal = (value: number) => value.toLocaleString('fr-FR', { maximumFractionDigits: 1 });
	/** How much more, or less, people leave than usual. */
	const difference = ({ departures, expected }: TrackNumbers) => (expected ? departures / expected - 1 : 0);
	const signed = (share: number) =>
		share
			.toLocaleString('fr-FR', { style: 'percent', maximumFractionDigits: 0, signDisplay: 'always' })
			.replace('-', '−');

	const notable = $derived(
		programming.tracks
			.filter(({ verdict }) => verdict === 'loses' || verdict === 'keeps')
			.sort((a, b) => difference(b) - difference(a))
	);
	const judged = $derived(programming.tracks.some(({ verdict }) => verdict !== 'not_enough_data'));
	const tracks = $derived.by(() => {
		if (sort === 'plays') return programming.tracks.toSorted((a, b) => b.plays - a.plays);
		if (sort === 'difference')
			return programming.tracks
				.filter(({ verdict }) => verdict !== 'not_enough_data')
				.toSorted((a, b) => difference(b) - difference(a));
		return programming.tracks;
	});

	function slotName({ id, name }: ProgramNumbers) {
		const slot = slots.find((slot) => slot.id === id);
		return slot ? `${name} (${slotTime(slot)})` : name;
	}

	const words = {
		not_enough_data: 'Pas assez de données',
		usual: 'Comme d’habitude',
		loses: 'Partent plus que d’habitude',
		keeps: 'Partent moins que d’habitude'
	};
	const exportCsv = () =>
		download(
			'morceaux.csv',
			['Titre', 'Artiste', 'Passages', 'Auditeurs en moyenne', 'Départs', 'Départs habituels', 'Avis'],
			tracks.map((track) => [
				track.title,
				track.artist,
				track.plays,
				Math.round(track.listeners * 100) / 100,
				track.departures,
				Math.round(track.expected * 10) / 10,
				words[track.verdict]
			])
		);
</script>

{#snippet programs(title: string, rows: ProgramNumbers[], name: (row: ProgramNumbers) => string)}
	{#if rows.length}
		<section class="card">
			<h2>{title}</h2>
			<div class="table-wrap">
				<table class="table">
					<thead>
						<tr>
							<th>Nom</th>
							<th class="number">À l’antenne</th>
							<th class="number">Auditeurs en moyenne</th>
							<th class="number">Écoutes commencées</th>
							<th class="number">Durée médiane</th>
							<th class="number">Restent 15 min</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as row (row.id)}
							<tr>
								<td>
									{#if row.color}<span class="dot" style:background={colour(row.color)}></span>{/if}
									{name(row)}
								</td>
								<td class="number">{length(row.seconds * 1000)}</td>
								<td class="number">{decimal(row.listeners)}</td>
								<td class="number">{row.listens ? row.listens.toLocaleString('fr-FR') : '–'}</td>
								<td class="number">{row.median === null ? '–' : length(row.median * 1000)}</td>
								<td class="number">
									{row.stay === null ? '–' : row.stay.toLocaleString('fr-FR', { style: 'percent' })}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>
	{/if}
{/snippet}

<div class="page">
	<section class="card">
		<h2>Morceaux qui sortent du lot</h2>
		{#if notable.length}
			<ul>
				{#each notable as track (track.id)}
					<li>
						<strong>{named(track)}</strong>
						<span>
							{signed(difference(track))} de départs par rapport à d’habitude ({track.departures} au lieu de
							{decimal(track.expected)}, en {count(track.plays, 'passage')})
						</span>
					</li>
				{/each}
			</ul>
		{:else}
			<p>
				{judged
					? 'Aucun morceau ne fait partir ou rester les gens plus que les autres.'
					: 'Pas encore assez de passages et de départs pour comparer les morceaux. Essaie une période plus longue.'}
			</p>
		{/if}
		<p class="muted note">
			Les départs pendant un morceau sont comparés à ceux des autres morceaux aux mêmes heures, pour des
			auditeurs arrivés depuis aussi longtemps. Un écart est affiché seulement si le hasard ne suffit pas à
			l’expliquer. C’est une coïncidence répétée, pas la preuve que le morceau en est la cause.
		</p>
	</section>

	{@render programs('Playlists', programming.playlists, ({ name }) => name)}
	{@render programs('Créneaux du planning', programming.slots, slotName)}

	<section class="card">
		<div class="page-head">
			<h2>Morceaux</h2>
			<div class="row">
				<select class="input" aria-label="Trier" bind:value={sort}>
					<option value="listeners">Les plus écoutés</option>
					<option value="plays">Les plus diffusés</option>
					<option value="difference">Ceux qui font le plus partir</option>
				</select>
				<button class="button" onclick={exportCsv}><Icon name="download" /> Exporter en CSV</button>
			</div>
		</div>
		{#if tracks.length}
			<div class="table-wrap">
				<table class="table">
					<thead>
						<tr>
							<th>Titre</th>
							<th class="number">Passages</th>
							<th class="number">Auditeurs en moyenne</th>
							<th class="number">Départs</th>
							<th class="number">Départs habituels</th>
							<th>Comparaison</th>
						</tr>
					</thead>
					<tbody>
						{#each everything ? tracks : tracks.slice(0, FIRST) as track (track.id)}
							<tr>
								<td>{named(track)}</td>
								<td class="number">{track.plays}</td>
								<td class="number">{decimal(track.listeners)}</td>
								<td class="number">{track.departures}</td>
								<td class="number">{decimal(track.expected)}</td>
								<td class={{ muted: track.verdict === 'not_enough_data' || track.verdict === 'usual' }}>
									{words[track.verdict]}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			{#if tracks.length > FIRST}
				<button class="button all" onclick={() => (everything = !everything)}>
					<Icon name={everything ? 'keyboard_arrow_up' : 'keyboard_arrow_down'} />
					{everything ? 'Réduire' : `Voir les ${tracks.length} morceaux`}
				</button>
			{/if}
		{:else}
			<p class="empty">Pas encore assez de données.</p>
		{/if}
	</section>
</div>

<style>
	li {
		display: grid;
		padding: 0.55rem 0;
	}
	li + li {
		border-top: 1px solid var(--line);
	}
	/* The figures scroll, the names stay readable. */
	td:first-child {
		min-width: 9rem;
	}
	.note {
		margin-top: 0.7rem;
		font-size: 0.87rem;
	}
	.row .input {
		width: auto;
	}
	.all {
		margin-top: 0.8rem;
	}
</style>
