<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Slot, StationDetails, Summary } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import Form from '#lib/components/Form.svelte';
	import { DAYS, hour, minutes } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	const DAY = 1440;
	/** Two weeks of categorical colours are not needed: past eight playlists, the name tells. */
	const COLOURS = 8;

	let slots = $state<Slot[]>([]);
	let playlists = $state<Summary[]>([]);
	let station = $state<StationDetails>();
	let form = $state<{
		id: number | null;
		playlist_id: number | null;
		days: number[];
		starts: string;
		ends: string;
		on_time: boolean;
	} | null>(null);

	const load = () =>
		attempt(async () => {
			[slots, playlists, station] = await Promise.all([
				get<Slot[]>(own('/slots')),
				get<Summary[]>(own('/playlists')),
				get<StationDetails>(own(''))
			]);
		});
	load();

	const name = (id: number | null) => playlists.find((playlist) => playlist.id === id)?.name ?? '';
	// By identifier, so that a playlist keeps its colour when others come and go.
	const colour = (id: number) => ((id - 1) % COLOURS) + 1;

	type Block = { slot: Slot; from: number; to: number; continues: boolean };
	/** What each day shows: a slot past midnight is drawn on two days. */
	const week = $derived.by(() => {
		const days: Block[][] = DAYS.map(() => []);
		for (const slot of slots) {
			for (const day of slot.days) {
				const end = slot.ends_at > slot.starts_at ? slot.ends_at : slot.ends_at + DAY;
				days[day]!.push({ slot, from: slot.starts_at, to: Math.min(end, DAY), continues: false });
				if (end > DAY) days[(day + 1) % 7]!.push({ slot, from: 0, to: end - DAY, continues: true });
			}
		}
		return days;
	});

	/** Day and minute at the station, not in the browser. */
	const here = $derived.by(() => {
		if (!station) return null;
		const parts = new Intl.DateTimeFormat('en-GB', {
			timeZone: station.timezone,
			weekday: 'short',
			hour: '2-digit',
			minute: '2-digit',
			hourCycle: 'h23'
		}).formatToParts(live.time * 1000);
		const part = (type: string) => parts.find((part) => part.type === type)?.value ?? '';
		return {
			day: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'].indexOf(part('weekday')),
			minute: Number(part('hour')) * 60 + Number(part('minute'))
		};
	});

	function create(day: number, event?: MouseEvent & { currentTarget: HTMLElement }) {
		let start = 8 * 60;
		// A click from the keyboard has no position.
		if (event?.detail) {
			const box = event.currentTarget.getBoundingClientRect();
			start = Math.floor((((event.clientY - box.top) / box.height) * DAY) / 60) * 60;
		}
		form = {
			id: null,
			playlist_id: playlists[0]?.id ?? null,
			days: [day],
			starts: hour(start),
			ends: hour((start + 120) % DAY),
			on_time: false
		};
	}

	function edit(slot: Slot) {
		form = {
			id: slot.id,
			playlist_id: slot.playlist_id,
			days: [...slot.days],
			starts: hour(slot.starts_at),
			ends: hour(slot.ends_at % DAY),
			on_time: slot.on_time
		};
	}

	async function save() {
		if (!form) return;
		const body = {
			playlist_id: form.playlist_id,
			days: [...form.days].sort(),
			starts_at: minutes(form.starts),
			ends_at: minutes(form.ends),
			on_time: form.on_time
		};
		await (form.id ? call('PUT', own(`/slots/${form.id}`), body) : call('POST', own('/slots'), body));
		form = null;
		await load();
	}

	async function remove() {
		if (await attempt(() => call('DELETE', own(`/slots/${form!.id}`)), 'Créneau supprimé.')) form = null;
		await load();
	}
</script>

<svelte:head><title>Planning · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Planning</h1>
			{#if station}
				<p class="muted">
					Heure de {station.timezone.replace('_', ' ')}. En dehors des créneaux&nbsp;:
					{station.playlist_id ? `« ${name(station.playlist_id)} »` : 'toute la bibliothèque, au hasard'}.
				</p>
			{/if}
		</div>
		<button
			class="button button--primary"
			disabled={!playlists.length}
			onclick={() => create(here?.day ?? 0)}
		>
			Nouveau créneau
		</button>
	</header>
	{#if station && !playlists.length}
		<p class="card empty">
			Un créneau diffuse une playlist. <a href={own('/playlists')}>Crée d’abord une playlist</a>.
		</p>
	{:else}
		<div class="scroll">
			<div class="week">
				<div class="hours" aria-hidden="true">
					{#each { length: 8 }, index}<span style:top="{(index / 8) * 100}%">{hour(index * 180)}</span>{/each}
				</div>
				{#each week as blocks, day (day)}
					<div class={['day', { today: here?.day === day }]}>
						<h2>{DAYS[day]}</h2>
						<div class="lane">
							<button
								class="free"
								aria-label="Ajouter un créneau le {DAYS[day]?.toLowerCase()}"
								onclick={(event) => create(day, event)}
							></button>
							{#each blocks as { slot, from, to, continues } (`${slot.id}-${continues}`)}
								<button
									class="slot"
									style:top="{(from / DAY) * 100}%"
									style:height="{((to - from) / DAY) * 100}%"
									style:--colour="var(--slot-{colour(slot.playlist_id)})"
									onclick={() => edit(slot)}
									title="{name(slot.playlist_id)}, {hour(slot.starts_at)} – {hour(slot.ends_at % DAY)}"
								>
									<strong>{name(slot.playlist_id)}</strong>
									<span>{hour(slot.starts_at)} – {hour(slot.ends_at % DAY)}</span>
								</button>
							{/each}
							{#if here?.day === day}<div class="now" style:top="{(here.minute / DAY) * 100}%"></div>{/if}
						</div>
					</div>
				{/each}
			</div>
		</div>
	{/if}
</div>

{#if form}
	<Dialog title={form.id ? 'Modifier le créneau' : 'Nouveau créneau'} onclose={() => (form = null)}>
		<Form submit={save} label="Enregistrer">
			{#snippet children({ errors })}
				{#if form}
					<label class="field">
						<span>Playlist</span>
						<select class="input" bind:value={form.playlist_id}>
							{#each playlists as playlist (playlist.id)}<option value={playlist.id}>
									{playlist.name}
								</option>{/each}
						</select>
						{#if errors.playlist_id}<span class="error">{errors.playlist_id}</span>{/if}
					</label>
					<fieldset>
						<legend>Jours</legend>
						{#each DAYS as day, index (day)}
							<label class="day-choice">
								<input type="checkbox" value={index} bind:group={form.days} /><span>{day.slice(0, 3)}</span>
							</label>
						{/each}
						{#if errors.days}<p class="error">Choisis au moins un jour.</p>{/if}
					</fieldset>
					<div class="times">
						<label class="field">
							<span>Début</span><input class="input" type="time" bind:value={form.starts} required />
						</label>
						<label class="field">
							<span>Fin</span><input class="input" type="time" bind:value={form.ends} required />
						</label>
					</div>
					{#if minutes(form.ends) <= minutes(form.starts)}
						<p class="muted">Se termine le lendemain à {form.ends}.</p>
					{/if}
					{#if errors.starts_at}<p class="error">{errors.starts_at}</p>{/if}
					<label class="check">
						<input type="checkbox" bind:checked={form.on_time} />
						<span>
							Commencer à l’heure pile
							<br /><small class="muted">
								Coupe le morceau en cours. Sinon, le créneau commence quand il se termine.
							</small>
						</span>
					</label>
				{/if}
			{/snippet}
			{#snippet extra()}
				{#if form?.id}
					<button class="button button--danger" type="button" onclick={remove}>Supprimer le créneau</button>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{/if}

<style>
	.week {
		--slot-1: light-dark(#2a78d6, #3987e5);
		--slot-2: light-dark(#eb6834, #d95926);
		--slot-3: light-dark(#1baf7a, #199e70);
		--slot-4: light-dark(#eda100, #c98500);
		--slot-5: light-dark(#d55181, #d55181);
		--slot-6: light-dark(#008300, #0ca30c);
		--slot-7: light-dark(#6250d6, #9085e9);
		--slot-8: light-dark(#e34948, #e66767);
		display: grid;
		grid-template-columns: 3rem repeat(7, minmax(6.5rem, 1fr));
		gap: 0.35rem;
		min-width: 52rem;
	}
	.scroll {
		overflow-x: auto;
	}
	.hours {
		position: relative;
		height: 44rem;
		margin-top: 2rem;
		color: var(--ink-3);
		font-size: 0.8rem;
		font-variant-numeric: tabular-nums;
	}
	.hours span {
		position: absolute;
		right: 0.35rem;
		transform: translateY(-50%);
	}
	.hours span:first-child {
		transform: none;
	}
	.day h2 {
		height: 2rem;
		font-size: 0.9rem;
		color: var(--ink-2);
	}
	.today h2 {
		color: var(--accent);
	}
	.lane {
		position: relative;
		height: 44rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background:
			repeating-linear-gradient(
				to bottom,
				transparent 0 calc(12.5% - 1px),
				var(--line) calc(12.5% - 1px) 12.5%
			),
			var(--surface);
		overflow: hidden;
	}
	.free {
		position: absolute;
		inset: 0;
		border: 0;
		background: none;
		cursor: copy;
	}
	.slot {
		position: absolute;
		inset-inline: 2px;
		display: flex;
		flex-direction: column;
		min-height: 1.3rem;
		padding: 0.1rem 0.45rem;
		border: 0;
		border-left: 4px solid var(--colour);
		border-radius: 5px;
		background: color-mix(in oklab, var(--colour) 20%, var(--surface));
		text-align: left;
		font-size: 0.8rem;
		line-height: 1.25;
		overflow: hidden;
		cursor: pointer;
	}
	.slot:hover {
		background: color-mix(in oklab, var(--colour) 32%, var(--surface));
	}
	.now {
		position: absolute;
		inset-inline: 0;
		height: 2px;
		background: var(--accent);
		pointer-events: none;
	}
	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 0.3rem;
		font-weight: 550;
		font-size: 0.9rem;
	}
	.day-choice {
		cursor: pointer;
	}
	.day-choice input {
		position: absolute;
		opacity: 0;
	}
	.day-choice span {
		display: block;
		padding: 0.3rem 0.65rem;
		border: 1px solid var(--line-strong);
		border-radius: 8px;
	}
	.day-choice input:checked + span {
		border-color: transparent;
		background: var(--accent);
		color: var(--accent-ink);
	}
	.day-choice input:focus-visible + span {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.times {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.8rem;
	}
	.error {
		width: 100%;
		color: var(--critical);
		font-size: 0.87rem;
	}
</style>
