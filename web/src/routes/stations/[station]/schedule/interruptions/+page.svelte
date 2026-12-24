<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import type { InterruptionDetails, StationDetails, Summary } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import InterruptionEditor from '#lib/components/InterruptionEditor.svelte';
	import Interruptions from '#lib/components/Interruptions.svelte';
	import ScheduleTabs from '#lib/components/ScheduleTabs.svelte';
	import Week from '#lib/components/Week.svelte';
	import { marks, when } from '#lib/interruptions.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	const DAY = 1440;

	let interruptions = $state<InterruptionDetails[]>();
	let playlists = $state<Summary[]>([]);
	let station = $state<StationDetails>();
	/** `null` for a new one. */
	let edited = $state<InterruptionDetails | null>();

	const load = () =>
		attempt(async () => {
			[interruptions, playlists, station] = await Promise.all([
				get<InterruptionDetails[]>(own('/interruptions')),
				get<Summary[]>(own('/playlists')),
				get<StationDetails>(own(''))
			]);
		});
	load();

	const marked = $derived(marks(interruptions ?? []));

	/** The one of a mark, or the list when there are several. */
	function pick(items: InterruptionDetails[]) {
		if (items.length === 1) edited = items[0];
		else document.getElementById('interruptions')?.scrollIntoView({ behavior: 'smooth' });
	}
</script>

<svelte:head><title>Interruptions · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Planning</h1>
			<p class="muted">
				Publicités, flash, top horaire : elles passent à leur heure, puis la clock reprend où elle en était.
			</p>
		</div>
		<button class="button button--primary" onclick={() => (edited = null)}>
			<Plus aria-hidden="true" /> Nouvelle interruption
		</button>
	</header>
	<ScheduleTabs />
	{#if station && interruptions?.length}
		<Interruptions
			{interruptions}
			timezone={station.timezone}
			onedit={(interruption) => (edited = interruption)}
			onchange={load}
		/>
		<Week timezone={station.timezone}>
			{#snippet day(day)}
				{#each marked[day] as { from, to, items } (`${items[0]!.id}-${from}`)}
					<button
						class={['mark', { span: to > from, late: to === from && from > DAY - 45 }]}
						style:top="{(from / DAY) * 100}%"
						style:height={to > from ? `${((to - from) / DAY) * 100}%` : null}
						title={items.map((item) => `${item.name}, ${when(item)}`).join('\n')}
						onclick={() => pick(items)}
					>
						<span>{items.map(({ name }) => name).join(', ')}</span>
					</button>
				{/each}
			{/snippet}
		</Week>
	{:else if interruptions}
		<p class="card empty">
			Aucune interruption. Exemple : les publicités du moment à 9 h, 12 h et 18 h, deux minutes au plus.
		</p>
	{/if}
</div>

{#if edited !== undefined}
	<InterruptionEditor
		interruption={edited}
		{playlists}
		onclose={() => (edited = undefined)}
		onsaved={() => {
			edited = undefined;
			load();
		}}
	/>
{/if}

<style>
	/* An interruption: a line at its time, or a dashed edge for as long as it repeats. */
	.mark {
		position: absolute;
		inset-inline: 0;
		display: flex;
		justify-content: end;
		height: 0;
		padding: 0;
		border: 0;
		border-top: 2px solid var(--ink-2);
		background: none;
		cursor: pointer;
	}
	.mark span {
		align-self: start;
		max-width: 75%;
		padding: 0 0.3rem;
		border-radius: 0 0 0 6px;
		background: var(--ink-2);
		color: var(--surface);
		font-size: 0.72rem;
		line-height: 1.3;
		white-space: nowrap;
		text-overflow: ellipsis;
		overflow: hidden;
	}
	/* Near midnight, there is no room left under the line. */
	.mark.late span {
		align-self: end;
		border-radius: 6px 0 0 0;
	}
	.mark.span {
		inset-inline: auto 0;
		width: 1rem;
		border-top: 0;
		border-right: 5px dashed var(--ink-2);
	}
	/* At its end: its start is often that of another one. */
	.mark.span span {
		position: absolute;
		bottom: 0;
		right: 0;
		max-width: 6rem;
	}
</style>
