<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Download from '@lucide/svelte/icons/download';
	import type { Numbers, Report } from '#lib/api.ts';
	import { download } from '#lib/csv.ts';
	import { show } from '#lib/dates.ts';
	import { count, DAYS, length } from '#lib/format.ts';
	import Chart from './Chart.svelte';

	let { report }: { report: Report } = $props();

	const RETENTION = [1, 5, 15, 30, 60];
	/** Under this many listenings, one person changes the curve. */
	const FEW = 30;

	const percent = (share: number | null | undefined) =>
		share === null || share === undefined
			? '–'
			: share.toLocaleString('fr-FR', { style: 'percent', maximumFractionDigits: 0 });
	const duration = (seconds: number | null) => (seconds === null ? '–' : length(seconds * 1000));
	const whole = (value: number | null) => value?.toLocaleString('fr-FR') ?? '–';

	const figures = $derived.by(() => {
		const { current, previous } = report;
		const figure = (name: string, key: keyof Numbers, text: (value: number | null) => string, hint = '') => {
			const [now, before] = [current[key], previous?.[key] ?? null];
			const change = now !== null && before ? now / before - 1 : null;
			return { name, value: text(now), change, before: text(before), hint };
		};
		return [
			figure('Auditeurs différents', 'listeners', whole),
			figure('Écoutes', 'listens', whole),
			figure('Temps d’écoute cumulé', 'seconds', duration),
			figure(
				'Durée médiane',
				'median',
				duration,
				current.mean === null ? '' : `Moyenne : ${duration(current.mean)}`
			),
			figure('Pic simultané', 'peak', whole)
		];
	});

	const units = {
		day: {
			each: 'par jour',
			short: { day: 'numeric', month: 'short' },
			long: { weekday: 'long', day: 'numeric', month: 'long' }
		},
		week: {
			each: 'par semaine',
			short: { day: 'numeric', month: 'short' },
			long: { day: 'numeric', month: 'long' }
		},
		month: { each: 'par mois', short: { month: 'short' }, long: { month: 'long', year: 'numeric' } }
	} as const;
	const unit = $derived(units[report.unit]);
	const name = (day: string) => (report.unit === 'week' ? 'Semaine du ' : '') + show(day, unit.long);

	const periods = $derived(
		report.periods.map((period) => ({
			name: show(period.starts_on, unit.short),
			value: period.listeners,
			detail:
				period.listeners === null
					? `${name(period.starts_on)} : nombre d’auditeurs inconnu`
					: `${name(period.starts_on)} : ${count(period.listeners, 'auditeur')}, ${count(period.listens, 'écoute')}`
		}))
	);

	const all = $derived(report.retention[0]);
	const curve = $derived(
		all && [
			{ name: '0', value: 100, detail: `${count(all.listens, 'écoute commencée', 'écoutes commencées')}` },
			...RETENTION.map((minutes, index) => {
				const share = all.shares[index] ?? null;
				return {
					name: `${minutes} min`,
					value: share === null ? null : share * 100,
					detail: `${percent(share)} écoutent encore après ${minutes} min`
				};
			})
		]
	);

	const busiest = $derived(Math.max(...report.week.flat().map((value) => value ?? 0), 0));
	const best = $derived.by(() => {
		if (!busiest) return '';
		const day = report.week.findIndex((hours) => hours.includes(busiest));
		const hour = report.week[day]!.indexOf(busiest);
		return `Le plus fort : ${DAYS[day]!.toLowerCase()} de ${hour} h à ${hour + 1} h, avec ${average(busiest)} auditeurs en moyenne.`;
	});
	const average = (value: number) =>
		value.toLocaleString('fr-FR', { maximumFractionDigits: value < 10 ? 1 : 0 });

	const countries = new Intl.DisplayNames('fr', { type: 'region' });
	const known = $derived(report.countries.some(({ code }) => code));
	const most = $derived(report.countries[0]?.listens ?? 1);

	const exportCsv = () =>
		download(
			`audience-${report.from}-${report.to}.csv`,
			['Début', 'Auditeurs', 'Écoutes', 'Secondes écoutées', 'Durée médiane (s)', 'Durée moyenne (s)', 'Pic'],
			report.periods.map((period) => [
				period.starts_on,
				period.listeners,
				period.listens,
				period.seconds,
				period.median,
				period.mean,
				period.peak
			])
		);
</script>

<div class="page">
	<dl class="card figures">
		{#each figures as { name, value, change, before, hint } (name)}
			<div class="figure">
				<dt>{name}</dt>
				<dd class="value">{value}</dd>
				<dd class="muted">
					{#if change !== null}
						<span title="Période précédente : {before}">
							{Math.abs(change) < 0.005
								? 'Stable'
								: change
										.toLocaleString('fr-FR', {
											style: 'percent',
											maximumFractionDigits: 0,
											signDisplay: 'always'
										})
										.replace('-', '−')}
						</span>
					{/if}
					{#if hint}<span class="hint">{hint}</span>{/if}
				</dd>
			</div>
		{/each}
	</dl>
	<p class="muted note">
		{report.previous
			? 'Comparé à la période précédente de même durée.'
			: 'Pas de comparaison : la station n’existait pas pendant toute la période précédente.'}
		{#if report.current.listeners === null}
			Le détail des écoutes de cette période est effacé : le nombre total d’auditeurs différents et les durées
			ne peuvent plus être calculés.
		{/if}
	</p>

	<section class="card">
		<div class="page-head">
			<h2>Auditeurs différents {unit.each}</h2>
			<button class="button" onclick={exportCsv}><Download aria-hidden="true" /> Exporter en CSV</button>
		</div>
		<Chart
			type="bar"
			label="Auditeurs différents {unit.each}, détaillés dans le tableau qui suit"
			points={periods}
		/>
		<details>
			<summary>Voir le tableau</summary>
			<div class="table-wrap">
				<table class="table">
					<thead>
						<tr>
							<th>Début</th><th class="number">Auditeurs</th><th class="number">Écoutes</th>
							<th class="number">Temps cumulé</th><th class="number">Durée médiane</th><th class="number">
								Pic
							</th>
						</tr>
					</thead>
					<tbody>
						{#each report.periods as period (period.starts_on)}
							<tr>
								<td>{show(period.starts_on, unit.long)}</td>
								<td class="number">{whole(period.listeners)}</td>
								<td class="number">{whole(period.listens)}</td>
								<td class="number">{duration(period.seconds)}</td>
								<td class="number">{duration(period.median)}</td>
								<td class="number">{whole(period.peak)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</details>
	</section>

	<section class="card">
		<h2>Heures de pointe</h2>
		<p class="muted">Nombre moyen d’auditeurs en même temps. {best}</p>
		<div class="table-wrap">
			<table class="heat">
				<thead>
					<tr>
						<td></td>
						{#each { length: 24 }, hour}<th scope="col">
								<span class={{ odd: hour % 3 }}>{hour} h</span>
							</th>{/each}
					</tr>
				</thead>
				<tbody>
					{#each report.week as hours, day (day)}
						<tr>
							<th scope="row">{DAYS[day]}</th>
							{#each hours as value, hour (hour)}
								<td
									title={value === null
										? `${DAYS[day]}, ${hour} h : pas encore de données`
										: `${DAYS[day]}, ${hour} h : ${average(value)}`}
									class={{ unknown: value === null }}
									style:--part="{value === null || !busiest ? 0 : Math.round((value / busiest) * 100)}%"
								>
									<span class="sr-only">{value === null ? 'inconnu' : average(value)}</span>
								</td>
							{/each}
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		<p class="scale muted" aria-hidden="true">
			0 <span></span>
			{average(busiest)}
		</p>
	</section>

	<div class="two">
		<section class="card">
			<h2>Combien de temps les gens restent</h2>
			{#if curve && all}
				<p class="muted">
					Part des auditeurs encore là après chaque durée.
					{#if all.listens < FEW}Peu d’écoutes sur cette période : à lire avec prudence.{/if}
				</p>
				<Chart
					type="line"
					label="Part des auditeurs encore là"
					points={curve}
					max={100}
					tick={(value) => `${value} %`}
				/>
				<details>
					<summary>Selon le jour où l’écoute commence</summary>
					<div class="table-wrap">
						<table class="table">
							<thead>
								<tr>
									<th>Jour</th><th class="number">Écoutes</th>
									{#each RETENTION as minutes (minutes)}<th class="number">{minutes} min</th>{/each}
								</tr>
							</thead>
							<tbody>
								{#each report.retention as { day, listens, shares } (day)}
									<tr>
										<td>{day === null ? 'Tous' : DAYS[day]}</td>
										<td class="number">{whole(listens)}</td>
										{#each shares as share, index (index)}<td class="number">
												{listens ? percent(share) : '–'}
											</td>{/each}
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				</details>
			{:else}
				<p class="empty">
					Le détail des écoutes de cette période est effacé. Choisis une période plus récente.
				</p>
			{/if}
		</section>

		{#if known}
			<section class="card">
				<h2>Pays</h2>
				<ul class="countries">
					{#each report.countries.slice(0, 8) as { code, listens } (code)}
						<li>
							<span>{code ? countries.of(code) : 'Inconnu'}</span>
							<span class="number">{whole(listens)}</span>
							<div style:width="{(listens / most) * 100}%"></div>
						</li>
					{/each}
				</ul>
				<p class="muted note">
					Écoutes par pays, estimé d’après l’adresse IP, qui n’est pas conservée.
					{#if report.country_source?.startsWith('DBIP')}
						<a href="https://db-ip.com" rel="noreferrer">IP Geolocation by DB-IP</a>
					{/if}
				</p>
			</section>
		{/if}
	</div>
</div>

<style>
	/* One card for all of them. Names, values and changes are level, even when a name takes two lines. */
	.figures {
		display: grid;
		grid-template-columns: repeat(5, auto);
		grid-template-rows: auto auto auto;
		gap: 0 1.2rem;
		margin: 0;
	}
	.figure {
		display: grid;
		grid-row: span 3;
		grid-template-rows: subgrid;
		align-content: start;
	}
	.figure + .figure {
		padding-left: 1.2rem;
		border-left: 1px solid var(--line);
	}
	dt {
		color: var(--ink-2);
	}
	@media (max-width: 64rem) {
		.figures {
			grid-template-columns: 1fr 1fr;
			grid-template-rows: none;
			row-gap: 1rem;
		}
		.figure {
			display: block;
			grid-row: auto;
		}
		.figure:nth-child(odd) {
			padding-left: 0;
			border-left: 0;
		}
	}
	dd {
		margin: 0;
	}
	.value {
		font-size: 1.9rem;
		font-weight: 600;
		line-height: 1.35;
		letter-spacing: -0.03em;
	}
	.hint {
		display: block;
	}
	/* What it says is about the figures. */
	dl + .note {
		margin-top: -1.4rem;
	}
	.note {
		font-size: 0.87rem;
	}
	summary {
		margin-top: 0.8rem;
		color: var(--ink-2);
		cursor: pointer;
	}
	.two {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(24rem, 100%), 1fr));
		gap: var(--gap);
	}
	.heat {
		width: 100%;
		min-width: 40rem;
		margin-top: 0.7rem;
		border-spacing: 2px;
		table-layout: fixed;
		font-size: 0.8rem;
	}
	.heat th {
		padding: 0;
		font-weight: 400;
		color: var(--ink-3);
		text-align: left;
		white-space: nowrap;
	}
	.heat thead td {
		width: 5rem;
	}
	.heat .odd {
		visibility: hidden;
	}
	.heat tbody td {
		height: 1.55rem;
		border-radius: 3px;
		background: color-mix(in oklab, var(--series) var(--part), var(--sunken));
	}
	.heat tbody td:hover {
		outline: 2px solid var(--ink);
	}
	.heat .unknown {
		background: none;
		box-shadow: inset 0 0 0 1px var(--line);
	}
	.scale {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 0.5rem;
		margin-top: 0.5rem;
		font-size: 0.8rem;
	}
	.scale span {
		width: 7rem;
		height: 0.6rem;
		border-radius: 3px;
		background: linear-gradient(in oklab to right, var(--sunken), var(--series));
	}
	.countries {
		display: grid;
		gap: 0.6rem;
		margin: 0.7rem 0;
	}
	.countries li {
		display: grid;
		grid-template-columns: 1fr auto;
	}
	.countries div {
		height: 6px;
		min-width: 2px;
		border-radius: 0 3px 3px 0;
		background: var(--series);
	}
</style>
