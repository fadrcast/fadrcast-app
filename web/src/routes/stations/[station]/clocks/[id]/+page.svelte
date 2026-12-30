<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ArrowDown from '@lucide/svelte/icons/arrow-down';
	import ArrowUp from '@lucide/svelte/icons/arrow-up';
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import GripVertical from '@lucide/svelte/icons/grip-vertical';
	import ListPlus from '@lucide/svelte/icons/list-plus';
	import Plus from '@lucide/svelte/icons/plus';
	import X from '@lucide/svelte/icons/x';
	import { tick } from 'svelte';
	import { beforeNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { ClockDetails, Slot, StationDetails, StepMode, Summary, Variety } from '#lib/api.ts';
	import { ApiError, call, get } from '#lib/client.ts';
	import { COLOURS, colour, shortages, slotTime } from '#lib/clocks.ts';
	import Field from '#lib/components/Field.svelte';
	import Shortages from '#lib/components/Shortages.svelte';
	import { ALL_CATEGORIES, CATEGORIES, clock as duration, count, length } from '#lib/format.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	/** As many as the server accepts. */
	const MOST = 100;

	type Row = { key: number; playlist_id: number; count: number; mode: StepMode };
	let last = 0;
	const row = (playlist_id: number, count = 1, mode: StepMode = 'shuffle'): Row => ({
		key: ++last,
		playlist_id,
		count,
		mode
	});

	/** Nothing in the address of a new one. */
	const id = $derived(page.params.id === 'new' ? null : Number(page.params.id));
	let ready = $state(false);
	let playlists = $state<Summary[]>([]);
	let slots = $state<Slot[]>([]);
	let usual = $state(false);
	let gaps = $state({ artist_gap: 0, title_gap: 0 });
	let varieties = $state<Variety[]>([]);
	let form = $state<{ name: string; color: number; steps: Row[] }>({ name: '', color: 1, steps: [] });
	let saved = $state('');
	let errors = $state<Record<string, string>>({});
	let busy = $state(false);
	let dragged = $state<number | null>(null);
	let list = $state<HTMLElement>();

	const body = $derived({
		name: form.name,
		color: form.color,
		steps: form.steps.map(({ playlist_id, count, mode }) => ({ playlist_id, count, mode }))
	});
	const changed = $derived(ready && JSON.stringify(body) !== saved);

	function take(clock: ClockDetails | null) {
		form = {
			name: clock?.name ?? '',
			color: clock?.color ?? 1 + Math.floor(Math.random() * COLOURS),
			steps: (clock?.steps ?? []).map((step) => row(step.playlist_id, step.count, step.mode))
		};
		saved = JSON.stringify(body);
		errors = {};
	}

	/** The one just created is already there. */
	let shown: number | null | undefined;
	$effect(() => {
		const asked = id;
		if (asked === shown) return;
		ready = false;
		attempt(async () => {
			const [clock, lists, week, station, music] = await Promise.all([
				asked ? get<ClockDetails>(own(`/clocks/${asked}`)) : null,
				get<Summary[]>(own('/playlists')),
				get<Slot[]>(own('/slots')),
				get<StationDetails>(own('')),
				get<Variety[]>(own('/library/variety'))
			]);
			if (asked !== id) return;
			playlists = lists;
			slots = week.filter((slot) => slot.clock_id === asked);
			usual = !!asked && station.clock_id === asked;
			gaps = station;
			varieties = music;
			take(clock);
			shown = asked;
			ready = true;
		});
	});

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		errors = {};
		try {
			const clock = await (id
				? call<ClockDetails>('PUT', own(`/clocks/${id}`), body)
				: call<ClockDetails>('POST', own('/clocks'), body));
			saved = JSON.stringify(body);
			toast('Clock enregistrée.');
			if (!id) {
				shown = clock.id;
				await goto(own(`/clocks/${clock.id}`), { replace: true });
			}
		} catch (error) {
			if (error instanceof ApiError) errors = error.fields;
			toast(error instanceof Error ? error.message : String(error), true);
			await tick();
			document.querySelector<HTMLElement>('.page [aria-invalid="true"]')?.focus();
		} finally {
			busy = false;
		}
	}

	beforeNavigate(({ cancel, type }) => {
		if (changed && !busy && (type === 'leave' || !confirm('Quitter sans enregistrer la clock ?'))) cancel();
	});

	const wrong = $derived(Object.entries(errors).find(([name]) => name.startsWith('steps')));
	/** `steps.3.count`: the step that is refused. */
	const refused = $derived(wrong ? Number(wrong[0].split('.')[1]) : NaN);

	const groups = $derived(
		ALL_CATEGORIES.map((category) => ({
			name: CATEGORIES[category].name,
			playlists: playlists.filter((playlist) => playlist.category === category)
		})).filter((group) => group.playlists.length)
	);

	/** Average duration of a track of this playlist, in milliseconds. Nothing: it has none that can play. */
	const averages = $derived(
		new Map(
			playlists.map((playlist) => [
				playlist.id,
				playlist.tracks_count > playlist.unplayable_count ? playlist.duration_ms / playlist.tracks_count : 0
			])
		)
	);
	const lasts = (step: Row) => (step.count || 0) * (averages.get(step.playlist_id) ?? 0);
	/** When each step starts, from the beginning of the round. */
	const starts = $derived.by(() => {
		let at = 0;
		return form.steps.map((step) => {
			const start = at;
			at += lasts(step);
			return start;
		});
	});
	const round = $derived(form.steps.reduce((sum, step) => sum + lasts(step), 0));
	const short = $derived(
		round
			? shortages(
					gaps,
					varieties,
					form.steps,
					round,
					(id) => playlists.find((list) => list.id === id)?.name ?? ''
				)
			: []
	);
	const titles = $derived(
		form.steps.reduce((sum, step) => sum + (averages.get(step.playlist_id) ? step.count || 0 : 0), 0)
	);

	type Share = { name: string; titles: number; lasts: number };
	/** What the steps add up to, by whatever a playlist belongs to. */
	function shares(of: (playlist: Summary) => string): Share[] {
		const all: Record<string, Share> = {};
		for (const step of form.steps) {
			const playlist = playlists.find(({ id }) => id === step.playlist_id);
			if (!playlist) continue;
			const name = of(playlist);
			const share = (all[name] ??= { name, titles: 0, lasts: 0 });
			share.titles += step.count || 0;
			share.lasts += lasts(step);
		}
		return Object.values(all).sort((a, b) => b.lasts - a.lasts || b.titles - a.titles);
	}
	const parts = $derived([
		{ title: 'Par catégorie', shares: shares((playlist) => CATEGORIES[playlist.category].name) },
		{ title: 'Par playlist', shares: shares((playlist) => playlist.name) }
	]);
	const percent = (part: number) =>
		(round ? part / round : 0).toLocaleString('fr-FR', { style: 'percent', maximumFractionDigits: 0 });

	function move(from: number, to: number) {
		if (to < 0 || to >= form.steps.length || from === to) return;
		form.steps.splice(to, 0, ...form.steps.splice(from, 1));
	}

	/** At the end, or after a step, as a copy of it. */
	async function add(after = form.steps.length - 1) {
		const model = form.steps[after];
		form.steps.splice(after + 1, 0, row(model?.playlist_id ?? playlists[0]!.id, model?.count, model?.mode));
		await tick();
		list?.children[after + 1]?.querySelector<HTMLElement>('select')?.focus();
	}
</script>

<svelte:head><title>{form.name || 'Nouvelle clock'} · Fadrcast</title></svelte:head>

<form class="page" onsubmit={save} novalidate>
	<header class="page-head">
		<div>
			<a class="back" href={own('/clocks')}><ChevronLeft aria-hidden="true" />Clocks</a>
			<h1>{form.name || 'Nouvelle clock'}</h1>
		</div>
		<div class="row">
			{#if changed}<span class="muted unsaved">Non enregistrée</span>{/if}
			<button class="button button--primary" disabled={!changed || busy}>
				{busy ? 'Un instant…' : 'Enregistrer'}
			</button>
		</div>
	</header>

	{#if ready}
		<div class="columns">
			<div class="main">
				<section class="card identity">
					<Field label="Nom" bind:value={form.name} error={errors.name} />
					<fieldset>
						<legend>Couleur</legend>
						<div class="colours">
							{#each { length: COLOURS }, index}
								<input
									type="radio"
									name="color"
									aria-label="Couleur {index + 1}"
									value={index + 1}
									bind:group={form.color}
									style:--colour={colour(index + 1)}
								/>
							{/each}
						</div>
					</fieldset>
				</section>

				<section class="card">
					<div class="page-head">
						<h2>Étapes</h2>
						<span class="muted">{form.steps.length} sur {MOST}</span>
					</div>
					{#if form.steps.length}
						<ol bind:this={list}>
							{#each form.steps as step, index (step.key)}
								{const silent = $derived(!averages.get(step.playlist_id))}
								<li
									class={{ dragged: dragged === index, refused: refused === index }}
									ondragover={(event) => {
										if (dragged === null) return;
										event.preventDefault();
										move(dragged, index);
										dragged = index;
									}}
									ondrop={(event) => event.preventDefault()}
								>
									<span
										class="handle"
										role="img"
										aria-label="Glisser l’étape {index + 1}"
										draggable="true"
										ondragstart={(event) => {
											dragged = index;
											event.dataTransfer!.effectAllowed = 'move';
											event.dataTransfer!.setDragImage(event.currentTarget.parentElement!, 10, 10);
										}}
										ondragend={() => (dragged = null)}
									>
										<GripVertical aria-hidden="true" />
									</span>
									<span class="place">{index + 1}</span>
									<input
										class="input count"
										type="number"
										min="1"
										max="1440"
										aria-label="Nombre de titres de l’étape {index + 1}"
										bind:value={step.count}
									/>
									<select
										class="input playlist"
										aria-label="Playlist de l’étape {index + 1}"
										bind:value={step.playlist_id}
									>
										{#each groups as group (group.name)}
											<optgroup label={group.name}>
												{#each group.playlists as { id, name } (id)}<option value={id}>{name}</option>{/each}
											</optgroup>
										{/each}
									</select>
									<select class="input mode" aria-label="Ordre de l’étape {index + 1}" bind:value={step.mode}>
										<option value="shuffle">Au hasard</option>
										<option value="sequential">Dans l’ordre</option>
										<option value="latest">Le plus récent</option>
									</select>
									<span class="start muted" title={silent ? undefined : 'Début dans le tour, en moyenne'}>
										{silent ? 'vide' : duration(starts[index]! / 1000)}
									</span>
									<span class="icons">
										<button
											class="button button--quiet button--icon"
											type="button"
											disabled={index === 0}
											onclick={() => move(index, index - 1)}
											aria-label="Monter l’étape {index + 1}"
											title="Monter"
										>
											<ArrowUp aria-hidden="true" />
										</button>
										<button
											class="button button--quiet button--icon"
											type="button"
											disabled={index === form.steps.length - 1}
											onclick={() => move(index, index + 1)}
											aria-label="Descendre l’étape {index + 1}"
											title="Descendre"
										>
											<ArrowDown aria-hidden="true" />
										</button>
										<button
											class="button button--quiet button--icon"
											type="button"
											disabled={form.steps.length >= MOST}
											onclick={() => add(index)}
											aria-label="Ajouter une étape après la {index + 1}"
											title="Ajouter une étape après"
										>
											<ListPlus aria-hidden="true" />
										</button>
										<button
											class="button button--quiet button--icon"
											type="button"
											onclick={() => form.steps.splice(index, 1)}
											aria-label="Retirer l’étape {index + 1}"
											title="Retirer"
										>
											<X aria-hidden="true" />
										</button>
									</span>
								</li>
							{/each}
						</ol>
					{/if}
					{#if wrong}<p class="error" role="alert">{wrong[1]}</p>{/if}
					{#if playlists.length}
						<button
							class="button add"
							type="button"
							disabled={form.steps.length >= MOST}
							onclick={() => add()}
						>
							<Plus aria-hidden="true" /> Ajouter une étape
						</button>
					{:else}
						<p class="muted">
							Une étape joue une playlist : <a href={own('/playlists')}>crées-en une</a> d’abord.
						</p>
					{/if}
					<div class="short"><Shortages list={short} /></div>
				</section>
			</div>

			<aside>
				<section class="card">
					<h2>Un tour</h2>
					{#if round}
						<p class="figure">{length(round)}</p>
						<p class="muted">{count(titles, 'titre')} en moyenne, puis la clock recommence.</p>
						{#each parts as { title, shares } (title)}
							<h3>{title}</h3>
							<ul class="shares">
								{#each shares as share (share.name)}
									<li>
										<span class="what">{share.name}</span>
										<span class="muted">{count(share.titles, 'titre')}</span>
										<span class="number">{percent(share.lasts)}</span>
										<div style:width="{round ? (share.lasts / round) * 100 : 0}%"></div>
									</li>
								{/each}
							</ul>
						{/each}
						<p class="muted note">En part du temps d’antenne.</p>
					{:else}
						<p class="muted">Rien à diffuser : toute la musique de la bibliothèque passe à sa place.</p>
					{/if}
				</section>
				<section class="card">
					<h2>Au planning</h2>
					{#if slots.length || usual}
						<ul class="slots">
							{#each slots as slot (slot.id)}<li>{slotTime(slot)}</li>{/each}
							{#if usual}<li>En dehors des créneaux</li>{/if}
						</ul>
					{:else}
						<p class="muted">Aucun créneau ne l’utilise.</p>
					{/if}
					<a class="button" href={own('/schedule')}>Ouvrir le planning</a>
				</section>
			</aside>
		</div>
	{/if}
</form>

<style>
	.columns {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 18rem;
		align-items: start;
		gap: var(--gap);
	}
	.main,
	aside {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--gap);
	}
	/* In view beside a long list. */
	aside {
		position: sticky;
		top: calc(var(--menu) + 1.2rem);
	}
	.short {
		margin-top: 1.1rem;
	}
	.identity {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.9rem 1.4rem;
	}
	fieldset {
		min-width: 0;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 0.3rem;
		padding: 0;
		font-weight: 600;
		font-size: 0.9rem;
	}
	.colours {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
		min-height: var(--control);
	}
	input[type='radio'] {
		width: 1.6rem;
		height: 1.6rem;
		margin: 0;
		border-radius: 50%;
		background: var(--colour);
		appearance: none;
		cursor: pointer;
	}
	input[type='radio']:checked {
		outline: 2px solid var(--ink);
		outline-offset: 2px;
	}
	.unsaved {
		font-size: 0.87rem;
	}
	ol li {
		display: grid;
		grid-template-columns: auto 1.8rem 4rem minmax(0, 1fr) 8.5rem 3.4rem auto;
		align-items: center;
		gap: 0.5rem;
		padding: 0.3rem 0;
		border-top: 1px solid var(--line);
	}
	.dragged {
		opacity: 0.4;
	}
	.refused {
		background: var(--critical-wash);
	}
	.handle {
		display: grid;
		margin-left: -0.35rem;
		color: var(--ink-3);
		cursor: grab;
	}
	.place,
	.start {
		font-size: 0.87rem;
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.place {
		color: var(--ink-3);
	}
	.icons .button {
		width: 1.9rem;
	}
	.icons > .button:last-child {
		margin-right: calc((1.15rem - 1.9rem) / 2 + 1px);
	}
	.add {
		margin-top: 0.6rem;
	}
	.error {
		margin-top: 0.6rem;
		color: var(--critical);
		font-size: 0.87rem;
	}
	.figure {
		font-size: 1.9rem;
		font-weight: 600;
		line-height: 1.35;
		letter-spacing: -0.03em;
	}
	h3 {
		margin: 1rem 0 0.5rem;
		font-size: 0.9rem;
		font-weight: 600;
	}
	.shares {
		display: grid;
		gap: 0.6rem;
	}
	.shares li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto 3.2rem;
		gap: 0 0.5rem;
	}
	.shares .what {
		overflow-wrap: anywhere;
	}
	.shares .muted,
	.note {
		font-size: 0.87rem;
	}
	.shares div {
		grid-column: 1 / -1;
		height: 6px;
		min-width: 2px;
		border-radius: 0 3px 3px 0;
		background: var(--series);
	}
	.note {
		margin-top: 0.8rem;
	}
	.slots {
		display: grid;
		gap: 0.3rem;
	}
	aside .button {
		margin-top: 0.8rem;
	}
	/* A finger cannot drag a row: it has the arrows. */
	@media (pointer: coarse) {
		.handle {
			display: none;
		}
		ol li {
			grid-template-columns: 1.8rem 4rem minmax(0, 1fr) 8.5rem 3.4rem auto;
		}
		.icons .button {
			width: 2.4rem;
		}
		.icons > .button:last-child {
			margin-right: calc((1.15rem - 2.4rem) / 2 + 1px);
		}
	}
	@media (max-width: 72rem) {
		.columns {
			grid-template-columns: minmax(0, 1fr);
		}
		aside {
			position: static;
			grid-template-columns: repeat(auto-fit, minmax(min(18rem, 100%), 1fr));
			align-items: start;
		}
	}
	/* Two lines: what plays, then how. */
	@media (max-width: 48rem) {
		.identity {
			grid-template-columns: minmax(0, 1fr);
		}
		ol li {
			grid-template-columns: 1.75rem 3.4rem minmax(0, 1fr) auto;
			padding: 0.5rem 0;
		}
		.handle,
		.start {
			display: none;
		}
		.playlist {
			grid-column: 3 / -1;
		}
		.mode {
			grid-column: 2 / 4;
		}
	}
</style>
