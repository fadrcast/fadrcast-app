<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { page } from '$app/state';
	import type { Programming, Report, Unit } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import Audience from '#lib/components/Audience.svelte';
	import LiveAudience from '#lib/components/LiveAudience.svelte';
	import Programs from '#lib/components/Programs.svelte';
	import { monday, month, shift, show, today, type Day } from '#lib/dates.ts';
	import { live } from '#lib/live.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	type Period = { from: Day; to: Day; unit?: Unit };

	const periods: Record<string, [string, (now: Day) => Period]> = {
		week: ['7 jours', (now) => ({ from: shift(now, -6), to: now, unit: 'day' })],
		month: ['30 jours', (now) => ({ from: shift(now, -29), to: now, unit: 'day' })],
		quarter: ['12 semaines', (now) => ({ from: shift(monday(now), -77), to: now, unit: 'week' })],
		year: ['12 mois', (now) => ({ from: month(now, -11), to: now, unit: 'month' })],
		custom: ['Dates', () => custom]
	};

	let choice = $state('week');
	let custom = $state<Period>({ from: '', to: '' });
	const views = { audience: 'Audience', programming: 'Programmation', live: 'En direct' };
	const view = $derived.by<keyof typeof views>(() => {
		const asked = page.url.searchParams.get('view') as keyof typeof views;
		return asked in views ? asked : 'audience';
	});
	let report = $state<Report>();
	let programming = $state<Programming>();
	let loading = $state(false);
	let request = 0;

	const timezone = $derived(live.now?.station.timezone);
	const period = $derived(timezone ? periods[choice]?.[1](today(timezone)) : undefined);

	$effect(() => {
		if (view === 'live' || !period?.from || !period.to || period.from > period.to) return;
		const query = new URLSearchParams(period);
		const wanted = view;
		const mine = ++request;
		loading = true;
		attempt(async () => {
			const [audience, programs] = await Promise.all([
				get<Report>(own(`/statistics?${query}`)),
				wanted === 'programming' ? get<Programming>(own(`/statistics/programming?${query}`)) : undefined
			]);
			// A slower, older answer must not replace a newer one.
			if (mine !== request) return;
			report = audience;
			programming = programs;
		}).finally(() => {
			if (mine === request) loading = false;
		});
	});

	function choose(event: Event & { currentTarget: HTMLInputElement }) {
		if (event.currentTarget.value === 'custom' && report) custom = { from: report.from, to: report.to };
	}

	const day = { day: 'numeric', month: 'long', year: 'numeric' } as const;
</script>

<svelte:head><title>Statistiques · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Statistiques</h1>
			<!-- Its line is kept while it loads, so that nothing moves. -->
			<p class="muted">
				{#if view === 'live'}Mis à jour en continu{:else if report}Du {show(report.from, day)} au {show(
						report.to,
						day
					)}{:else}Chargement…{/if}
			</p>
		</div>
		{#if view !== 'live'}<div class="row">
				<fieldset class="choice">
					<legend class="sr-only">Période</legend>
					{#each Object.entries(periods) as [key, [name]] (key)}
						<label>
							<input type="radio" name="period" value={key} bind:group={choice} onchange={choose} /><span>
								{name}
							</span>
						</label>
					{/each}
				</fieldset>
				{#if choice === 'custom'}
					<input
						class="input date"
						type="date"
						aria-label="Premier jour"
						bind:value={custom.from}
						max={custom.to}
					/>
					<input
						class="input date"
						type="date"
						aria-label="Dernier jour"
						bind:value={custom.to}
						min={custom.from}
					/>
				{/if}
			</div>{/if}
	</header>

	<nav class="tabs" aria-label="Vue">
		{#each Object.entries(views) as [key, name] (key)}
			<a href="?view={key}" aria-current={key === view ? 'page' : undefined} data-sveltekit-reset="false">
				{name}
			</a>
		{/each}
	</nav>
	<div class={{ loading: loading && view !== 'live' }} aria-busy={loading}>
		{#if view === 'live'}
			<LiveAudience />
		{:else if report && !report.current.seconds}
			<p class="card empty">
				Personne n’a écouté la station sur cette période. Les statistiques se remplissent dès la première
				écoute de plus de 10 secondes.
			</p>
		{:else if view === 'audience' && report}
			<Audience {report} />
		{:else if view === 'programming' && programming}
			<Programs {programming} />
		{/if}
	</div>
</div>

<style>
	.choice {
		display: flex;
		max-width: 100%;
		overflow-x: auto;
		scrollbar-width: none;
		margin: 0;
		padding: 0.2rem;
		border: 0;
		border-radius: var(--radius);
		background: var(--sunken);
	}
	.choice input {
		position: absolute;
		opacity: 0;
	}
	/* Holds its invisible input, which would otherwise make the page wider. */
	.choice label {
		position: relative;
		flex: none;
	}
	.choice span {
		display: grid;
		align-items: center;
		min-height: calc(var(--control) - 0.4rem);
		padding: 0 0.75rem;
		border-radius: var(--radius);
		color: var(--ink-2);
		cursor: pointer;
	}
	.choice input:checked + span {
		background: var(--surface);
		color: var(--ink);
		font-weight: 600;
		box-shadow: 0 1px 2px rgb(0 0 0 / 0.15);
	}
	.choice input:focus-visible + span {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.date {
		width: auto;
	}
	.loading {
		opacity: 0.55;
	}
</style>
