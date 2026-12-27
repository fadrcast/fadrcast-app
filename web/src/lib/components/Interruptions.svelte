<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ArrowDown from '@lucide/svelte/icons/arrow-down';
	import ArrowUp from '@lucide/svelte/icons/arrow-up';
	import Pencil from '@lucide/svelte/icons/pencil';
	import type { InterruptionDetails } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { DAY, hour, localTime } from '#lib/format.ts';
	import { next, pageOf, times, warning, what, when } from '#lib/interruptions.ts';
	import { live } from '#lib/live.svelte.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let {
		interruptions,
		timezone,
		onedit,
		onchange
	}: {
		interruptions: InterruptionDetails[];
		timezone: string;
		onedit: (interruption: InterruptionDetails) => void;
		onchange: () => void;
	} = $props();

	const minute = $derived(localTime(live.time, timezone).minute);

	/** One line of the drawing at each of these minutes. */
	const lines = (all: number[]) => all.map((minute) => `M${minute % DAY} 0V1`).join('');
	const HOURS = Array.from({ length: 9 }, (_, index) => index * 180);

	const move = (index: number, by: number) =>
		attempt(async () => {
			const ids = interruptions.map(({ id }) => id);
			ids.splice(index + by, 0, ...ids.splice(index, 1));
			await call('PUT', own('/interruptions/order'), { ids });
			onchange();
		});
</script>

<section class="card" id="interruptions">
	<ol>
		{#each interruptions as interruption, index (interruption.id)}
			{const alarm = $derived(interruption.active && warning(interruption.outlook, interruption.ads))}
			<li class={{ paused: !interruption.active }}>
				<div class="text">
					<strong>{interruption.name}</strong>
					{#if !interruption.active}<span class="tag">En pause</span>{/if}
					<span class="tag">{interruption.on_time ? 'Heure pile' : 'Fin du titre'}</span>
					<p>{what(interruption)}</p>
					{#if interruption.active && interruption.outlook.page}
						<p class="muted">Au prochain passage : {pageOf(interruption.outlook.page)}</p>
					{/if}
					{#if alarm}<p class="alarm">{alarm}</p>{/if}
				</div>
				<div class="plan">
					<div class="when">
						<p>{when(interruption)}</p>
						{#if interruption.next_at}
							<p class="muted">Prochaine : {next(interruption.next_at, live.time, timezone)}</p>
						{/if}
					</div>
					<svg viewBox="0 0 {DAY} 1" preserveAspectRatio="none" aria-hidden="true">
						<path class="grid" d={lines(HOURS.slice(1, -1))} />
						<path class="times" d={lines(times(interruption))} />
						<path class="now" d={lines([minute])} />
					</svg>
					<div class="hours" aria-hidden="true">
						{#each HOURS as at (at)}<span style:left="{(at / DAY) * 100}%">{hour(at)}</span>{/each}
					</div>
				</div>
				<div class="icons">
					{#if interruptions.length > 1}
						<button
							class="button button--quiet button--icon"
							disabled={index === 0}
							onclick={() => move(index, -1)}
							aria-label="Passer « {interruption.name} » plus tôt"
							title="Plus tôt"
						>
							<ArrowUp aria-hidden="true" />
						</button>
						<button
							class="button button--quiet button--icon"
							disabled={index === interruptions.length - 1}
							onclick={() => move(index, 1)}
							aria-label="Passer « {interruption.name} » plus tard"
							title="Plus tard"
						>
							<ArrowDown aria-hidden="true" />
						</button>
					{/if}
					<button
						class="button button--quiet button--icon"
						onclick={() => onedit(interruption)}
						aria-label="Modifier « {interruption.name} »"
						title="Modifier"
					>
						<Pencil aria-hidden="true" />
					</button>
				</div>
			</li>
		{/each}
	</ol>
	<p class="muted legend">
		Un trait par passage ; le trait orange marque l’heure actuelle.
		{#if interruptions.length > 1}
			À la même heure, les interruptions se suivent dans l’ordre de la liste, celles à l’heure pile d’abord.
		{/if}
	</p>
</section>

<style>
	ol {
		container-type: inline-size;
	}
	li {
		display: grid;
		grid-template-columns: minmax(0, 2fr) minmax(0, 3fr) auto;
		gap: 0.7rem 1.6rem;
		padding: 1rem 0;
		border-top: 1px solid var(--line);
	}
	li:first-child {
		padding-top: 0;
		border-top: 0;
	}
	li:last-child {
		padding-bottom: 0;
	}
	.legend {
		margin-top: 0.9rem;
		font-size: 0.87rem;
	}
	.text {
		overflow-wrap: anywhere;
	}
	.text p {
		color: var(--ink-2);
	}
	.text p.alarm {
		color: var(--critical);
	}
	.paused :is(.text, .text p, .when) {
		color: var(--ink-3);
	}
	.when {
		color: var(--ink);
	}
	/* A whole day from left to right, the same width for all: what is close in time is on the same vertical. */
	svg {
		display: block;
		width: 100%;
		height: 1.6rem;
		/* A time at midnight is on the edge. */
		overflow: visible;
		margin-top: 0.4rem;
		border-radius: 6px;
		background: var(--sunken);
	}
	path {
		fill: none;
		stroke-width: 1px;
		vector-effect: non-scaling-stroke;
	}
	.grid {
		stroke: var(--line-strong);
	}
	.times {
		stroke: var(--ink);
		stroke-width: 3px;
	}
	.paused .times {
		stroke: var(--ink-3);
	}
	.now {
		stroke: var(--accent);
		stroke-width: 2px;
	}
	.hours {
		position: relative;
		height: 1.1rem;
		color: var(--ink-3);
		font-size: 0.72rem;
		line-height: 1.1rem;
		font-variant-numeric: tabular-nums;
	}
	.hours span {
		position: absolute;
		transform: translateX(-50%);
	}
	.hours span:first-child {
		transform: none;
	}
	.hours span:last-child {
		transform: translateX(-100%);
	}
	.icons {
		align-self: start;
	}
	@container (max-width: 52rem) {
		li {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.plan {
			grid-row: 2;
			grid-column: 1 / -1;
		}
	}
	@container (max-width: 30rem) {
		.hours span:nth-child(even) {
			display: none;
		}
	}
</style>
