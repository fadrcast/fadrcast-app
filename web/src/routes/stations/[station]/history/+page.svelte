<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Download from '@lucide/svelte/icons/download';
	import type { MissedInterruption, Play } from '#lib/api.ts';
	import { get, type Page } from '#lib/client.ts';
	import { download } from '#lib/csv.ts';
	import { ALL_CATEGORIES, CATEGORIES, at, clock, count, kind, named } from '#lib/format.ts';
	import { MISSED } from '#lib/interruptions.ts';
	import { live } from '#lib/live.svelte.ts';
	import Pager from '#lib/components/Pager.svelte';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let filters = $state({ kind: '', from: '', to: '' });
	let number = $state(1);
	let plays = $state<Page<Play>>();
	let missed = $state<MissedInterruption[]>([]);
	let exporting = $state(false);

	const timezone = $derived(live.now?.station.timezone ?? 'UTC');
	const address = (page: number, per_page: number) => {
		const chosen = Object.entries(filters).filter(([, value]) => value);
		return own(
			`/history?${new URLSearchParams([...chosen, ['page', `${page}`], ['per_page', `${per_page}`]])}`
		);
	};

	$effect(() => {
		const url = address(number, 50);
		attempt(async () => {
			const answer = await get<Page<Play>>(url);
			if (url === address(number, 50)) plays = answer;
		});
	});
	attempt(async () => (missed = await get<MissedInterruption[]>(own('/interruptions/missed'))));

	const day = (unix: number) =>
		at(unix, timezone, { day: '2-digit', month: '2-digit', year: 'numeric', second: '2-digit' });
	const length = (play: Play) => (play.ended_at ? play.ended_at - play.started_at : null);

	const save = () =>
		attempt(async () => {
			exporting = true;
			try {
				const all: Play[] = [];
				for (let page = 1, last = 1; page <= last; page++) {
					const answer = await get<Page<Play>>(address(page, 500));
					all.push(...answer.data);
					last = answer.last_page;
				}
				download(
					'historique.csv',
					['Date et heure', 'Type', 'Titre', 'Artiste', 'Interruption', 'Durée (s)'],
					all.map((play) => [
						day(play.started_at),
						kind(play.kind),
						play.title,
						play.artist,
						play.interruption,
						length(play)
					])
				);
			} finally {
				exporting = false;
			}
		});
</script>

<svelte:head><title>Historique · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Historique</h1>
			<p class="muted">Tout ce qui est passé à l’antenne.</p>
		</div>
		<button class="button" disabled={exporting || !plays?.total} onclick={save}>
			<Download aria-hidden="true" />
			{exporting ? 'Un instant…' : 'Exporter en CSV'}
		</button>
	</header>
	<div class="row filters">
		<label class="field">
			<span>Type</span>
			<select class="input" bind:value={filters.kind} onchange={() => (number = 1)}>
				<option value="">Tout</option>
				{#each ALL_CATEGORIES as category (category)}
					<option value={category}>{CATEGORIES[category].name}</option>
				{/each}
				<option value="live">Directs</option>
			</select>
		</label>
		<label class="field">
			<span>Du</span>
			<input class="input" type="date" bind:value={filters.from} onchange={() => (number = 1)} />
		</label>
		<label class="field">
			<span>Au</span>
			<input class="input" type="date" bind:value={filters.to} onchange={() => (number = 1)} />
		</label>
	</div>
	{#if plays?.data.length}
		<section class="card">
			<div class="table-wrap">
				<table class="table">
					<thead>
						<tr>
							<th>Heure</th><th>Titre</th><th class="wide">Type</th><th class="wide">Interruption</th><th
								class="number"
							>
								Durée
							</th>
						</tr>
					</thead>
					<tbody>
						{#each plays.data as play (play.id)}
							{const seconds = $derived(length(play))}
							<tr>
								<td class="time">{day(play.started_at)}</td>
								<td>{named(play)}</td>
								<td class="wide">{kind(play.kind)}</td>
								<td class="wide">{play.interruption ?? ''}</td>
								<td class="number">{seconds === null ? 'en cours' : clock(seconds)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<Pager total={count(plays.total, 'passage')} last={plays.last_page} bind:number />
		</section>
	{:else if plays}
		<p class="card empty">Rien n’est passé à l’antenne avec ces critères.</p>
	{/if}
	{#if missed.length}
		<section class="card">
			<h2>Interruptions non diffusées</h2>
			<ul>
				{#each missed as { id, name, reason, due_at } (id)}
					<li><span class="muted time">{day(due_at)}</span> {name} : {MISSED[reason]}.</li>
				{/each}
			</ul>
		</section>
	{/if}
</div>

<style>
	.filters {
		align-items: end;
	}
	.time {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	li {
		padding: 0.25rem 0;
	}
	@media (max-width: 40rem) {
		.wide {
			display: none;
		}
		td.time {
			width: 6.5rem;
			color: var(--ink-3);
			white-space: normal;
		}
		.filters .field {
			flex: 1 1 8rem;
		}
		.filters .field:first-child {
			flex-basis: 100%;
		}
	}
</style>
