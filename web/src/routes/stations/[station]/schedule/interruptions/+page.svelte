<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import type { InterruptionDetails, StationDetails } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import Interruptions from '#lib/components/Interruptions.svelte';
	import ScheduleTabs from '#lib/components/ScheduleTabs.svelte';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	let interruptions = $state<InterruptionDetails[]>();
	let station = $state<StationDetails>();

	const load = () =>
		attempt(async () => {
			[interruptions, station] = await Promise.all([
				get<InterruptionDetails[]>(own('/interruptions')),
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
		<a class="button button--primary" href={own('/schedule/interruptions/new')}>
			<Plus aria-hidden="true" /> Nouvelle interruption
		</a>
	</header>
	<ScheduleTabs />
	{#if station && interruptions?.length}
		<Interruptions {interruptions} timezone={station.timezone} onchange={load} />
	{:else if interruptions}
		<p class="card empty">
			Aucune interruption. Exemple : les publicités du moment à 9 h, 12 h et 18 h, deux minutes au plus.
		</p>
	{/if}
</div>
