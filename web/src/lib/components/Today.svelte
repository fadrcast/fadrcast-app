<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { Report } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import { shift, today } from '#lib/dates.ts';
	import { DAYS, count, localTime } from '#lib/format.ts';
	import { own } from '#lib/station.svelte.ts';

	/** People at each hour of the day, next to the same day a week ago. */
	let { timezone, time, listeners }: { timezone: string; time: number; listeners: number } = $props();

	let hours = $state<(number | null)[]>([]);
	let before = $state<(number | null)[]>([]);
	const here = $derived(localTime(time, timezone));
	const weekday = $derived(here.day);
	const hour = $derived(Math.floor(here.minute / 60));

	/** The hour that goes on is counted again now and then. */
	const turn = $derived(Math.floor(time / 300));
	// Every message of the server brings a new object: only a change of value asks again.
	const zone = $derived(timezone);
	$effect(() => {
		void turn;
		const day = today(zone);
		const row = weekday;
		const read = async (day: string) => {
			const { week } = await get<Report>(own(`/statistics?from=${day}&to=${day}&unit=day`));
			return week[row] ?? [];
		};
		Promise.all([read(day), read(shift(day, -7))])
			.then((days) => ([hours, before] = days))
			.catch(() => {});
	});

	const compared = $derived(before.some((value) => value));
	const most = $derived(Math.max(1, ...hours.map(Number), ...(compared ? before.map(Number) : [])));
	const name = $derived(`${DAYS[weekday]!.toLowerCase()} dernier`);
	const people = (value: number | null | undefined) => count(Math.round((value ?? 0) * 10) / 10, 'auditeur');
	const says = (index: number) =>
		[
			`${index} h`,
			hours[index] == null ? null : people(hours[index]),
			compared ? `${people(before[index])} ${name}` : null
		]
			.filter(Boolean)
			.join(', ');
</script>

<section aria-labelledby="today">
	<div class="head">
		<h2 id="today">Aujourd’hui</h2>
		<p>
			<b>{listeners.toLocaleString('fr-FR')}</b>
			{listeners < 2 ? 'auditeur' : 'auditeurs'} en ce moment
		</p>
		{#if compared}<p class="key">{name}</p>{/if}
		<a href={own('/statistics')}><Icon name="bar_chart" /> Statistiques</a>
	</div>
	<div
		class="chart"
		role="img"
		aria-label="Auditeurs en moyenne à chaque heure de la journée{compared ? `, comparés à ${name}` : ''}."
	>
		{#each { length: 24 }, index (index)}
			<div class="hour" title={says(index)}>
				{#if compared}<i style:height="{(Number(before[index]) / most) * 100}%"></i>{/if}
				<b class={{ now: index === hour }} style:height="{(Number(hours[index]) / most) * 100}%"></b>
			</div>
		{/each}
	</div>
	<div class="axis" aria-hidden="true">
		{#each { length: 24 }, index (index)}<span>{index % 3 ? '' : `${index} h`}</span>{/each}
	</div>
</section>

<style>
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 1.2rem;
		margin-bottom: 0.9rem;
	}
	p {
		color: var(--ink-2);
	}
	p b {
		color: var(--ink);
		font-size: 1.2rem;
		font-weight: 750;
		font-variant-numeric: tabular-nums;
	}
	.key::before {
		content: '';
		display: inline-block;
		width: 0.8rem;
		height: 0.8rem;
		margin-right: 0.4rem;
		background: var(--before);
		vertical-align: -0.05em;
	}
	a {
		display: inline-flex;
		align-items: center;
		align-self: center;
		gap: 0.3rem;
		margin-left: auto;
	}
	.chart,
	.axis {
		display: grid;
		grid-template-columns: repeat(24, minmax(0, 1fr));
	}
	.chart {
		height: 9rem;
		border-bottom: 1px solid var(--line-strong);
	}
	.hour {
		position: relative;
	}
	.hour:hover {
		background: var(--sunken);
	}
	/* Last week stands behind, a little wider. */
	.hour :is(i, b) {
		position: absolute;
		bottom: 0;
		inset-inline: 0 10%;
		background: var(--before);
	}
	.hour b {
		inset-inline: 20% 30%;
		background: var(--series);
	}
	.hour .now {
		background: var(--live);
		box-shadow: inset 0 0 0 1.5px var(--accent);
	}
	.axis {
		padding-top: 0.35rem;
		color: var(--ink-3);
		font-size: 0.87rem;
		font-variant-numeric: tabular-nums;
	}
	.axis span {
		white-space: nowrap;
	}
	@media (max-width: 48rem) {
		.axis span:nth-child(6n + 4) {
			visibility: hidden;
		}
	}
</style>
