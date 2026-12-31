<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { ClockDetails, Report, Slot, StationDetails } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import { colour, slotTime } from '#lib/clocks.ts';
	import Days from '#lib/components/Days.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Form from '#lib/components/Form.svelte';
	import ScheduleTabs from '#lib/components/ScheduleTabs.svelte';
	import Week from '#lib/components/Week.svelte';
	import { shift, today } from '#lib/dates.ts';
	import { DAY, DAYS, hour, minutes } from '#lib/format.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	let slots = $state<Slot[]>([]);
	let clocks = $state<ClockDetails[]>([]);
	let station = $state<StationDetails>();
	let form = $state<{
		id: number | null;
		clock_id: number | null;
		days: number[];
		starts: string;
		ends: string;
		on_time: boolean;
	} | null>(null);

	const load = () =>
		attempt(async () => {
			[slots, clocks, station] = await Promise.all([
				get<Slot[]>(own('/slots')),
				get<ClockDetails[]>(own('/clocks')),
				get<StationDetails>(own(''))
			]);
		});
	load();

	/** Average number of people at each hour of each day, over four weeks. */
	let audience = $state<(number | null)[][]>([]);
	const timezone = $derived(station?.timezone);
	$effect(() => {
		if (!timezone) return;
		const day = today(timezone);
		get<Report>(own(`/statistics?from=${shift(day, -28)}&to=${shift(day, -1)}&unit=week`))
			.then(({ week }) => (audience = week))
			.catch(() => {});
	});
	const most = $derived(Math.max(0, ...audience.flat().map(Number)));
	const curve = (day: number) =>
		(audience[day] ?? [])
			.map((people, index) => `${(index + 0.5) * 60},${98 - (Number(people) / most) * 96}`)
			.join(' ');

	const clockOf = (id: number | null) => clocks.find((clock) => clock.id === id);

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

	function create(day: number, event?: MouseEvent & { currentTarget: HTMLElement }) {
		let start = 8 * 60;
		// A click from the keyboard has no position.
		if (event?.detail) {
			const box = event.currentTarget.getBoundingClientRect();
			start = Math.floor((((event.clientX - box.left) / box.width) * DAY) / 60) * 60;
		}
		form = {
			id: null,
			clock_id: clocks[0]?.id ?? null,
			days: [day],
			starts: hour(start),
			ends: hour((start + 120) % DAY),
			on_time: false
		};
	}

	function edit(slot: Slot) {
		form = {
			id: slot.id,
			clock_id: slot.clock_id,
			days: [...slot.days],
			starts: hour(slot.starts_at),
			ends: hour(slot.ends_at % DAY),
			on_time: slot.on_time
		};
	}

	async function save() {
		if (!form) return;
		const body = {
			clock_id: form.clock_id,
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
					{station.clock_id ? `« ${clockOf(station.clock_id)?.name} »` : 'toute la musique, au hasard'}.
					{#if most}La courbe montre l’audience moyenne à chaque heure.{/if}
				</p>
			{/if}
		</div>
		<button class="button button--primary" disabled={!clocks.length} onclick={() => create(0)}>
			<Icon name="add" /> Nouveau créneau
		</button>
	</header>
	<ScheduleTabs />
	{#if station && !clocks.length}
		<div class="card empty">
			<p>Un créneau diffuse une clock : une suite de playlists qui tourne en boucle.</p>
			<a class="button button--primary" href={own('/clocks/new')}><Icon name="add" /> Créer une clock</a>
		</div>
	{:else if station}
		<Week timezone={station.timezone}>
			{#snippet day(day)}
				<button
					class="free"
					aria-label="Ajouter un créneau le {DAYS[day]?.toLowerCase()}"
					onclick={(event) => create(day, event)}
				></button>
				{@render audienceOf(day, 0, DAY)}
				{#each week[day]! as { slot, from, to, continues } (`${slot.id}-${continues}`)}
					{const clock = $derived(clockOf(slot.clock_id))}
					<button
						class="slot"
						style:left="{(from / DAY) * 100}%"
						style:width="{((to - from) / DAY) * 100}%"
						style:--colour={colour(clock?.color ?? 1)}
						onclick={() => edit(slot)}
						title="{clock?.name}, {slotTime(slot)}"
					>
						<span class="block">
							<span class="what"><strong>{clock?.name}</strong> {hour(slot.starts_at)}</span>
							{@render audienceOf(day, from, to)}
						</span>
					</button>
				{/each}
			{/snippet}
		</Week>
	{/if}
</div>

<!-- The part of the curve between two times: over a clock, it is as dark as its name. -->
{#snippet audienceOf(day: number, from: number, to: number)}
	{#if most}
		<svg viewBox="{from} 0 {to - from} 100" preserveAspectRatio="none" aria-hidden="true">
			<polyline points={curve(day)} />
		</svg>
	{/if}
{/snippet}

{#if form}
	<Dialog title={form.id ? 'Modifier le créneau' : 'Nouveau créneau'} onclose={() => (form = null)}>
		<Form submit={save} label="Enregistrer">
			{#snippet children({ errors })}
				{#if form}
					<label class="field">
						<span>Clock</span>
						<select class="input" bind:value={form.clock_id}>
							{#each clocks as { id, name } (id)}<option value={id}>{name}</option>{/each}
						</select>
						{#if errors.clock_id}<span class="error">{errors.clock_id}</span>{/if}
					</label>
					<Days bind:value={form.days} error={errors.days && 'Choisis au moins un jour.'} />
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
					<button class="button button--danger" type="button" onclick={remove}>
						<Icon name="delete" /> Supprimer
					</button>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{/if}

<style>
	.empty .button {
		margin-top: 0.8rem;
	}
	.free {
		position: absolute;
		inset: 0;
		border: 0;
		background: none;
		cursor: copy;
	}
	/* The gap between two slots is in them: the curve goes from one to the other without a jump. */
	.slot {
		position: absolute;
		inset-block: 0.4rem;
		padding: 0 1px;
		border: 0;
		background: none;
		color: var(--clock-ink);
		text-align: left;
		cursor: pointer;
	}
	.block {
		position: relative;
		display: block;
		height: 100%;
		border-radius: var(--radius);
		background: var(--colour);
		/* Not `hidden`: the name would no longer follow the scroll. */
		overflow: clip;
	}
	.slot:hover .block {
		background: color-mix(in oklab, var(--colour) 82%, white);
	}
	.what {
		/* In view for as long as its slot is. */
		position: sticky;
		left: calc(var(--names) + 0.5rem);
		display: inline-block;
		max-width: calc(100% - 1rem);
		margin: 0.35rem 0.5rem;
		overflow: hidden;
		font-size: 0.87rem;
		font-stretch: 90%;
		line-height: 1.3;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-variant-numeric: tabular-nums;
	}
	.what strong {
		margin-right: 0.3rem;
		font-size: 1rem;
		font-weight: 650;
	}
	svg {
		position: absolute;
		left: 0;
		bottom: 0;
		width: 100%;
		height: 2rem;
		pointer-events: none;
	}
	.free ~ svg {
		bottom: 0.4rem;
	}
	polyline {
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linejoin: round;
		vector-effect: non-scaling-stroke;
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
