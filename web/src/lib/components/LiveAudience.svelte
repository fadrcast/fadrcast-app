<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Live } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import { at, clock, count } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';
	import Chart from './Chart.svelte';

	let answer = $state<Live>();
	let asking = false;
	let again = false;

	/** Seconds between two questions, at least. */
	const REST = 5;
	/** One question at a time: during a rush of listeners, the last answer is the one that counts. */
	async function load() {
		if (asking) return void (again = true);
		asking = true;
		do {
			again = false;
			await attempt(async () => (answer = await get<Live>(own('/statistics/live'))));
			await new Promise((done) => setTimeout(done, REST * 1000));
		} while (again);
		asking = false;
	}
	// The server says when someone comes or leaves, and speaks every 20 seconds anyway.
	$effect(() => {
		if (live.now) load();
	});

	const timezone = $derived(live.now?.station.timezone ?? 'UTC');
	const points = $derived(
		(answer?.curve ?? []).map((moment) => ({
			name: at(moment.at, timezone),
			value: moment.listeners,
			detail: count(moment.listeners, 'auditeur')
		}))
	);
	const most = $derived(Math.max(0, ...points.map(({ value }) => value)));
	const countries = new Intl.DisplayNames('fr', { type: 'region' });
	const from = (country: string | null) => (country ? countries.of(country) : 'Pays inconnu');
	const since = (start: number) => clock(live.time - start);
</script>

{#if answer}
	<div class="page">
		<section class="card">
			<div class="head">
				<div>
					<h2>En ce moment</h2>
					<p class="now" role="status">{count(answer.listeners, 'auditeur')}</p>
				</div>
				<p class="muted">6 dernières heures, {most} au plus en même temps</p>
			</div>
			<Chart type="line" dense label="Auditeurs en même temps sur les 6 dernières heures" {points} />
		</section>
		<div class="two">
			<section class="card">
				<h2>À l’écoute</h2>
				{#if answer.people.length}
					<table class="table">
						<thead>
							<tr><th>Lecteur</th><th>Pays</th><th class="number">Écoute depuis</th></tr>
						</thead>
						<tbody>
							{#each answer.people as person (person.id)}
								<tr>
									<td>{person.player ?? 'Inconnu'}</td>
									<td>{from(person.country)}</td>
									<td class="number">{since(person.since)}</td>
								</tr>
							{/each}
						</tbody>
					</table>
					{#if answer.listeners > answer.people.length}
						<p class="muted note">Les {answer.people.length} plus anciens.</p>
					{/if}
				{:else}
					<p class="empty">Personne n’écoute en ce moment.</p>
				{/if}
			</section>
			<section class="card">
				<h2>Arrivées et départs</h2>
				{#if answer.moves.length}
					<table class="table">
						<thead>
							<tr><th>Heure</th><th></th><th>Lecteur</th><th class="wide">Pays</th></tr>
						</thead>
						<tbody>
							{#each answer.moves as move (`${move.id}-${move.stayed === null}`)}
								<tr>
									<td class="time">{at(move.at, timezone)}</td>
									<td>
										{#if move.stayed === null}Arrivée{:else}
											Départ <span class="muted">après {clock(move.stayed)}</span>
										{/if}
									</td>
									<td>{move.player ?? 'Inconnu'}</td>
									<td class="wide">{from(move.country)}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				{:else}
					<p class="empty">Aucun mouvement ces 6 dernières heures.</p>
				{/if}
			</section>
		</div>
		<p class="muted note">
			Une ligne par connexion au flux, sans adresse IP. Les robots et les outils de surveillance ne comptent
			pas.
		</p>
	</div>
{/if}

<style>
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: end;
		justify-content: space-between;
		gap: 0.3rem 1rem;
		margin-bottom: 0.8rem;
	}
	.now {
		font-size: 1.9rem;
		font-weight: 600;
		line-height: 1.35;
		letter-spacing: -0.03em;
	}
	.two {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(26rem, 100%), 1fr));
		align-items: start;
		gap: var(--gap);
	}
	.time {
		font-variant-numeric: tabular-nums;
	}
	.note {
		font-size: 0.87rem;
	}
	.table + .note {
		margin-top: 0.8rem;
	}
	@media (max-width: 48rem) {
		.wide {
			display: none;
		}
	}
</style>
