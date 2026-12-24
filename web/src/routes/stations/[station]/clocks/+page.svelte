<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Copy from '@lucide/svelte/icons/copy';
	import Plus from '@lucide/svelte/icons/plus';
	import Trash from '@lucide/svelte/icons/trash-2';
	import type { ClockDetails, Slot, StationDetails, Summary } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import { colour, roundOf, slotTime, stepName } from '#lib/clocks.ts';
	import ClockEditor from '#lib/components/ClockEditor.svelte';
	import Confirm from '#lib/components/Confirm.svelte';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let clocks = $state<ClockDetails[]>();
	let slots = $state<Slot[]>([]);
	let playlists = $state<Summary[]>([]);
	let usual = $state<number | null>(null);
	/** `null` for a new one. */
	let edited = $state<ClockDetails | null>();
	let removing = $state<ClockDetails | null>(null);

	const load = () =>
		attempt(async () => {
			const [all, week, lists, station] = await Promise.all([
				get<ClockDetails[]>(own('/clocks')),
				get<Slot[]>(own('/slots')),
				get<Summary[]>(own('/playlists')),
				get<StationDetails>(own(''))
			]);
			[clocks, slots, playlists, usual] = [all, week, lists, station.clock_id];
		});
	load();

	const slotsOf = (id: number) => slots.filter((slot) => slot.clock_id === id);

	const duplicate = ({ name, color, steps }: ClockDetails) =>
		attempt(async () => {
			const taken = (name: string) => clocks!.some((clock) => clock.name === name);
			let copy = `${name} (copie)`;
			for (let number = 2; taken(copy); number++) copy = `${name} (copie ${number})`;
			const body = {
				name: copy,
				color,
				steps: steps.map(({ playlist_id, count, mode }) => ({ playlist_id, count, mode }))
			};
			await call('POST', own('/clocks'), body);
			await load();
		}, 'Clock dupliquée.');

	const remove = () =>
		attempt(async () => {
			await call('DELETE', own(`/clocks/${removing!.id}`));
			removing = null;
			await load();
		}, 'Clock supprimée.');
</script>

<svelte:head><title>Clocks · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Clocks</h1>
			<p class="muted">
				Une clock enchaîne des étapes, puis recommence, pendant tout son créneau du planning.
			</p>
		</div>
		<button class="button button--primary" onclick={() => (edited = null)}>
			<Plus aria-hidden="true" /> Nouvelle clock
		</button>
	</header>
	{#if clocks?.length}
		<ul class="list">
			{#each clocks as clock (clock.id)}
				{const used = $derived(slotsOf(clock.id))}
				<li class="card">
					<div class="head">
						<span class="dot" style:background={colour(clock.color)}></span>
						<h2>{clock.name}</h2>
						{#if clock.id === usual}<span class="tag">Hors planning</span>{/if}
						{#if used.length}<span class="tag">Au planning</span>{/if}
					</div>
					<ol>
						{#each clock.steps as step, index (index)}
							<li class={{ empty: step.average_ms === null }}>
								{stepName(step)}{#if step.mode === 'sequential'}<span class="muted">, dans l’ordre</span>{/if}
								{#if step.average_ms === null}<span class="muted">(rien à diffuser)</span>{/if}
							</li>
						{/each}
					</ol>
					<p class="muted">{roundOf(clock)}</p>
					<div class="row">
						<button class="button" onclick={() => (edited = clock)}>Modifier</button>
						<span class="icons">
							<button
								class="button button--quiet button--icon"
								onclick={() => duplicate(clock)}
								aria-label="Dupliquer « {clock.name} »"
								title="Dupliquer"
							>
								<Copy aria-hidden="true" />
							</button>
							<button
								class="button button--quiet button--danger button--icon"
								onclick={() => (removing = clock)}
								aria-label="Supprimer « {clock.name} »"
								title="Supprimer"
							>
								<Trash aria-hidden="true" />
							</button>
						</span>
					</div>
				</li>
			{/each}
		</ul>
	{:else if clocks}
		<p class="card none">
			Aucune clock. En attendant, toute la musique de la bibliothèque passe à l’antenne au hasard.
			<br />Exemple : 1 jingle, 2 titres récents, 1 classique, puis on recommence.
		</p>
	{/if}
</div>

{#if edited !== undefined}
	<ClockEditor
		clock={edited}
		{playlists}
		onclose={() => (edited = undefined)}
		onsaved={() => {
			edited = undefined;
			load();
		}}
	/>
{/if}

{#if removing}
	{const used = $derived(slotsOf(removing.id))}
	<Confirm
		title="Supprimer « {removing.name} » ?"
		label="Supprimer la clock"
		onconfirm={remove}
		onclose={() => (removing = null)}
	>
		{#if used.length}
			<p>
				{used.length > 1 ? 'Ces créneaux du planning disparaissent' : 'Ce créneau du planning disparaît'} avec elle
				:
			</p>
			<ul class="slots">
				{#each used as slot (slot.id)}<li>{slotTime(slot)}</li>{/each}
			</ul>
		{/if}
		{#if removing.id === usual}
			<p>Elle passe en dehors du planning : toute la musique de la bibliothèque la remplacera, au hasard.</p>
		{/if}
		<p>Les playlists et les fichiers restent.</p>
	</Confirm>
{/if}

<style>
	.list {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(19rem, 1fr));
		gap: 0.9rem;
	}
	.card {
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
	}
	.none {
		text-align: center;
	}
	h2 {
		margin: 0;
	}
	.icons {
		margin-left: auto;
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	ol {
		flex: 1;
	}
	.empty {
		color: var(--ink-3);
	}
	.slots {
		padding-left: 1.1rem;
		list-style: disc;
	}
</style>
