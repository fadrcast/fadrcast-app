<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import type { ClockDetails, InterruptionDetails, Slot, StationDetails, Summary } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import { colour, slotTime } from '#lib/clocks.ts';
	import ClockEditor from '#lib/components/ClockEditor.svelte';
	import Days from '#lib/components/Days.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Form from '#lib/components/Form.svelte';
	import InterruptionEditor from '#lib/components/InterruptionEditor.svelte';
	import Interruptions from '#lib/components/Interruptions.svelte';
	import { DAYS, hour, minutes } from '#lib/format.ts';
	import { marks, when } from '#lib/interruptions.ts';
	import { live } from '#lib/live.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	const DAY = 1440;
	/** Under this many minutes, a slot has room for one line only. */
	const SHORT = 80;

	let slots = $state<Slot[]>([]);
	let clocks = $state<ClockDetails[]>([]);
	let playlists = $state<Summary[]>([]);
	let creating = $state(false);
	let interruptions = $state<InterruptionDetails[]>([]);
	/** `null` for a new one. */
	let interrupting = $state<InterruptionDetails | null>();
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
			[slots, clocks, playlists, interruptions, station] = await Promise.all([
				get<Slot[]>(own('/slots')),
				get<ClockDetails[]>(own('/clocks')),
				get<Summary[]>(own('/playlists')),
				get<InterruptionDetails[]>(own('/interruptions')),
				get<StationDetails>(own(''))
			]);
		});
	load();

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

	const marked = $derived(marks(interruptions));

	/** The one of a mark, or the list when there are several. */
	function pick(items: InterruptionDetails[]) {
		if (items.length === 1) interrupting = items[0];
		else document.getElementById('interruptions')?.scrollIntoView({ behavior: 'smooth' });
	}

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

	let scroller = $state<HTMLElement>();
	/** On a phone, the week is wider than the screen: open it on today. */
	const today = $derived(here?.day);
	$effect(() => {
		if (!scroller || today === undefined) return;
		const column = scroller.querySelectorAll<HTMLElement>('.day')[today];
		const hours = scroller.querySelector<HTMLElement>('.hours');
		if (column && hours) scroller.scrollLeft = column.offsetLeft - hours.offsetLeft - hours.offsetWidth - 8;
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
				</p>
			{/if}
		</div>
		<button class="button button--primary" disabled={!clocks.length} onclick={() => create(here?.day ?? 0)}>
			<Plus aria-hidden="true" /> Nouveau créneau
		</button>
	</header>
	{#if station && !clocks.length}
		<div class="card empty">
			<p>Un créneau diffuse une clock : une suite de playlists qui tourne en boucle.</p>
			<button class="button button--primary" onclick={() => (creating = true)}>Créer une clock</button>
		</div>
	{:else}
		<div class="scroll" bind:this={scroller}>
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
								{const clock = $derived(clockOf(slot.clock_id))}
								<button
									class={['slot', { short: to - from < SHORT }]}
									style:top="{(from / DAY) * 100}%"
									style:height="{((to - from) / DAY) * 100}%"
									style:--colour={colour(clock?.color ?? 1)}
									onclick={() => edit(slot)}
									title="{clock?.name}, {slotTime(slot)}"
								>
									<strong>{clock?.name}</strong>
									<span>
										{hour(slot.starts_at)}{#if to - from >= SHORT}&nbsp;– {hour(slot.ends_at % DAY)}{/if}
									</span>
								</button>
							{/each}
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
							{#if here?.day === day}<div class="now" style:top="{(here.minute / DAY) * 100}%"></div>{/if}
						</div>
					</div>
				{/each}
			</div>
		</div>
	{/if}
	{#if station}
		<Interruptions
			{interruptions}
			timezone={station.timezone}
			onedit={(interruption) => (interrupting = interruption)}
			onchange={load}
		/>
	{/if}
</div>

{#if interrupting !== undefined}
	<InterruptionEditor
		interruption={interrupting}
		{playlists}
		onclose={() => (interrupting = undefined)}
		onsaved={() => {
			interrupting = undefined;
			load();
		}}
	/>
{/if}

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
					<div class="row">
						<button class="button" type="button" onclick={() => (creating = true)}>Nouvelle clock</button>
					</div>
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
					<button class="button button--danger" type="button" onclick={remove}>Supprimer</button>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{/if}

{#if creating}
	<ClockEditor
		clock={null}
		{playlists}
		onclose={() => (creating = false)}
		onsaved={async (clock) => {
			creating = false;
			await load();
			if (form) form.clock_id = clock.id;
		}}
	/>
{/if}

<style>
	.week {
		display: grid;
		grid-template-columns: 3rem repeat(7, minmax(6.5rem, 1fr));
		gap: 0.35rem;
		min-width: 52rem;
	}
	.empty .button {
		margin-top: 0.8rem;
	}
	.scroll {
		position: relative;
		overflow-x: auto;
	}
	/* They stay in view when the days scroll under them. */
	.hours {
		position: sticky;
		left: 0;
		z-index: 2;
		height: 44rem;
		margin-top: 2rem;
		background: var(--page);
		color: var(--ink-3);
		font-size: 0.8rem;
		font-variant-numeric: tabular-nums;
	}
	.hours span {
		position: absolute;
		right: 0.35rem;
		line-height: 1;
		transform: translateY(-50%);
	}
	/* Its middle would be in the names of the days. */
	.hours span:first-child {
		transform: translateY(2px);
	}
	.day h2 {
		height: 2rem;
		padding-left: 0.2rem;
		font-size: 0.9rem;
		line-height: 2rem;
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
		min-height: 1.35rem;
		padding: 0.2rem 0.45rem;
		border: 1px solid color-mix(in oklab, var(--colour) 65%, var(--surface));
		border-radius: 6px;
		background: color-mix(in oklab, var(--colour) 20%, var(--surface));
		text-align: left;
		font-size: 0.8rem;
		line-height: 1.25;
		overflow: hidden;
		cursor: pointer;
	}
	.slot :is(strong, span) {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.slot.short {
		flex-direction: row;
		align-items: center;
		gap: 0.4rem;
		padding-block: 0;
		line-height: 1;
	}
	.slot.short span {
		flex: none;
	}
	.slot.short strong {
		flex: 0 1 auto;
	}
	.slot:hover {
		background: color-mix(in oklab, var(--colour) 32%, var(--surface));
	}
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
	.now {
		position: absolute;
		inset-inline: 0;
		height: 2px;
		background: var(--accent);
		pointer-events: none;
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
