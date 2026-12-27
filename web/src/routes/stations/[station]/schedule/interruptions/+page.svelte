<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import type { InterruptionDetails, StationDetails, Summary } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import InterruptionEditor from '#lib/components/InterruptionEditor.svelte';
	import Interruptions from '#lib/components/Interruptions.svelte';
	import ScheduleTabs from '#lib/components/ScheduleTabs.svelte';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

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
