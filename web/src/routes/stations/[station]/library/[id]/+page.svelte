<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import Crosshair from '@lucide/svelte/icons/crosshair';
	import Play from '@lucide/svelte/icons/play';
	import Search from '@lucide/svelte/icons/search';
	import Square from '@lucide/svelte/icons/square';
	import X from '@lucide/svelte/icons/x';
	import ZoomIn from '@lucide/svelte/icons/zoom-in';
	import ZoomOut from '@lucide/svelte/icons/zoom-out';
	import { beforeNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import type { Point, Points, Track } from '#lib/api.ts';
	import { call, download, get, type Page } from '#lib/client.ts';
	import Waveform from '#lib/components/Waveform.svelte';
	import { named } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { ALL_POINTS, POINTS, Sound, bounds, clamp, mix, parse, precise } from '#lib/mixing.svelte.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	const url = $derived(own(`/tracks/${page.params.id}`));
	const sound = new Sound();
	let track = $state<Track>();
	let waveform = $state.raw<Uint8Array>();
	let points = $state<Points>({ start: null, intro: null, next: null, end: null });
	/** Chosen by hand: the others follow the suggestions. */
	let chosen = $state<Point[]>([]);
	let changed = $state(false);
	let saving = $state(false);
	let view = $state({ from: 0, to: 1 });
	let cursor = $state(0);
	let drawing = $state<Waveform>();
	/** Where in the file the sound that is heard comes from. */
	let origin = $state(0);
	let search = $state('');
	let found = $state<Track[]>([]);
	let following = $state<number>();

	function take(answer: Track) {
		track = answer;
		points = { ...answer.points };
		chosen = [...answer.points_by_hand];
		changed = false;
	}

	$effect(() => {
		const asked = url;
		track = waveform = undefined;
		attempt(async () => {
			const [answer, bytes] = await Promise.all([get<Track>(asked), download(`${asked}/waveform`)]);
			if (asked !== url) return;
			take(answer);
			waveform = new Uint8Array(bytes);
			view = { from: 0, to: answer.duration_ms };
			cursor = answer.points.start ?? 0;
		});
		return () => sound.stop();
	});

	$effect(() => {
		const query = new URLSearchParams({ state: 'playable', per_page: '50', search: search.trim() });
		const timer = setTimeout(
			() =>
				attempt(async () => {
					const { data } = await get<Page<Track>>(own(`/tracks?${query}`));
					found = data.filter(({ id }) => id !== Number(page.params.id));
					if (!found.some(({ id }) => id === following)) following = found[0]?.id;
				}),
			search ? 200 : 0
		);
		return () => clearTimeout(timer);
	});

	const duration = $derived(track?.duration_ms ?? 0);
	const start = $derived(points.start ?? 0);
	const end = $derived(points.end ?? duration);
	const next = $derived(found.find(({ id }) => id === following));
	const transition = $derived(
		track && next
			? mix({ track, points, byHand: chosen.includes('next') }, next, live.now?.station.crossfade ?? 0)
			: null
	);
	const head = $derived(sound.playing && sound.elapsed ? origin + sound.elapsed : null);

	function set(point: Point, at: number | null) {
		points[point] = at;
		if (!chosen.includes(point)) chosen.push(point);
		changed = true;
	}

	function place(point: Point, at: number | null) {
		set(point, at === null ? null : clamp(at, bounds(point, points, duration)));
	}

	function suggest(point: Point) {
		points[point] = track!.points_found[point];
		chosen = chosen.filter((name) => name !== point);
		changed = true;
	}

	async function save() {
		saving = true;
		const body = Object.fromEntries(chosen.map((point) => [point, points[point]]));
		await attempt(async () => take(await call<Track>('PUT', `${url}/points`, body)), 'Points enregistrés.');
		saving = false;
	}

	/** Hear a part of the file, or stop it. */
	function hear(name: string, from: number, to: number) {
		if (sound.playing === name) return sound.stop();
		from = Math.max(from, 0);
		origin = from;
		return attempt(() =>
			sound.play(name, [{ track: url, from, length: Math.max(Math.min(to, duration) - from, 1) }])
		);
	}

	function hearPoint(point: Point) {
		const at = points[point]!;
		return hear(point, at - (point === 'start' ? 0 : 3000), at + (point === 'end' ? 0 : 3000));
	}

	const AROUND = 8000;
	function hearTransition() {
		if (sound.playing === 'transition') return sound.stop();
		if (!next || !transition) return;
		const { overlap, fadeIn } = transition;
		const from = Math.max(start, end - overlap - AROUND);
		const first = next.points.start ?? 0;
		const last = Math.min(first + overlap + AROUND, next.points.end ?? next.duration_ms);
		origin = from;
		drawing?.show(from - 1000, end - from + 3000);
		return attempt(() =>
			sound.play('transition', [
				{ track: url, from, length: end - from, fadeOut: overlap },
				{
					track: own(`/tracks/${next.id}`),
					from: first,
					length: last - first,
					after: end - overlap - from,
					fadeIn: fadeIn ? overlap : 0
				}
			])
		);
	}

	beforeNavigate(({ cancel, type }) => {
		if (changed && (type === 'leave' || !confirm('Quitter sans enregistrer les points ?'))) cancel();
	});
	const seconds = (ms: number) => (ms / 1000).toLocaleString('fr-FR', { maximumFractionDigits: 1 });
</script>

<svelte:head><title>Points de mixage · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<a class="back" href={own(`/library?category=${track?.category ?? 'music'}`)}>
				<ChevronLeft aria-hidden="true" />Bibliothèque
			</a>
			<h1>{track ? named(track) : 'Points de mixage'}</h1>
		</div>
		<div class="row">
			<button class="button" disabled={!changed} onclick={() => take(track!)}>Annuler</button>
			<button class="button button--primary" disabled={!changed || saving} onclick={save}>
				Enregistrer les points
			</button>
		</div>
	</header>

	{#if track && waveform}
		<section class="card">
			<Waveform
				bind:this={drawing}
				bind:view
				bind:cursor
				{waveform}
				{duration}
				{points}
				{head}
				onmove={set}
			/>
			<div class="row tools">
				<button class="button" onclick={() => hear('cursor', cursor, cursor + 60_000)}>
					{#if sound.playing === 'cursor'}<Square aria-hidden="true" />{:else}<Play aria-hidden="true" />{/if}
					{sound.playing === 'cursor' ? 'Arrêter' : `Écouter depuis ${precise(cursor)}`}
				</button>
				<span class="row zoom">
					<button class="button" onclick={() => drawing?.show(start - 2000, 15_000)}>Début</button>
					<button class="button" onclick={() => drawing?.show(end - 23_000, 25_000)}>Fin</button>
					<button class="button" onclick={() => drawing?.show(0, duration)}>Tout</button>
					<button
						class="button button--icon"
						onclick={() => drawing?.zoom(0.5)}
						aria-label="Zoomer"
						title="Zoomer"
					>
						<ZoomIn aria-hidden="true" />
					</button>
					<button
						class="button button--icon"
						onclick={() => drawing?.zoom(2)}
						aria-label="Dézoomer"
						title="Dézoomer"
					>
						<ZoomOut aria-hidden="true" />
					</button>
				</span>
			</div>
			<ul>
				{#each ALL_POINTS as point (point)}
					{const at = $derived(points[point])}
					{const byHand = $derived(chosen.includes(point))}
					<li>
						<div class="name">
							<strong>{POINTS[point].name}</strong>
							{#if !byHand && at !== null}<span class="tag">Suggéré</span>{/if}
							<small>{POINTS[point].hint}</small>
						</div>
						<input
							class="input"
							aria-label={POINTS[point].name}
							placeholder="–"
							value={at === null ? '' : precise(at)}
							onchange={(event) => {
								const text = event.currentTarget.value;
								const value = parse(text);
								if (value !== null || !text.trim()) place(point, value);
								event.currentTarget.value = points[point] === null ? '' : precise(points[point]);
							}}
						/>
						<div class="actions">
							<button
								class="button button--icon"
								disabled={at === null}
								onclick={() => hearPoint(point)}
								aria-label="{sound.playing === point ? 'Arrêter' : 'Écouter'} : {POINTS[point].name}"
								title={sound.playing === point ? 'Arrêter' : 'Écouter'}
							>
								{#if sound.playing === point}<Square aria-hidden="true" />{:else}<Play
										aria-hidden="true"
									/>{/if}
							</button>
							<button class="button" onclick={() => place(point, cursor)}>
								<Crosshair aria-hidden="true" />
								<span class="long">Placer au curseur</span><span class="short">Au curseur</span>
							</button>
							{#if point !== 'intro'}
								<button class="button suggest" disabled={!byHand} onclick={() => suggest(point)}>
									Suggestion
								</button>
							{/if}
							<button
								class="button button--quiet button--icon erase"
								disabled={at === null}
								onclick={() => place(point, null)}
								aria-label="Effacer : {POINTS[point].name}"
								title="Effacer"
							>
								<X aria-hidden="true" />
							</button>
						</div>
					</li>
				{/each}
			</ul>
		</section>

		<section class="card">
			<h2>Enchaînement</h2>
			<div class="row following">
				<div class="search">
					<Search aria-hidden="true" />
					<input
						class="input"
						type="search"
						placeholder="Chercher le titre suivant"
						aria-label="Chercher le titre suivant"
						bind:value={search}
					/>
				</div>
				<select class="input" aria-label="Titre suivant" bind:value={following}>
					{#each found as track (track.id)}<option value={track.id}>{named(track)}</option>{/each}
				</select>
				<button class="button button--primary" disabled={!next} onclick={hearTransition}>
					{#if sound.playing === 'transition'}<Square aria-hidden="true" />{:else}<Play
							aria-hidden="true"
						/>{/if}
					{sound.playing === 'transition' ? 'Arrêter' : 'Écouter l’enchaînement'}
				</button>
			</div>
			{#if transition}
				<p class="muted">
					{#if !transition.overlap}
						L’un après l’autre, sans mélange.
					{:else if transition.fadeIn}
						Sans point de départ : fondu enchaîné de la radio, {seconds(transition.overlap)} s.
					{:else}
						Le titre suivant démarre à plein volume, {seconds(transition.overlap)} s avant la fin.
					{/if}
				</p>
			{/if}
		</section>
	{/if}
</div>

<style>
	.tools {
		justify-content: space-between;
		margin: 0.8rem 0;
	}
	.zoom {
		gap: 0.35rem;
	}
	/* Each kind of button has its column, whatever the point allows. */
	li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 7rem auto;
		align-items: center;
		gap: 0.5rem 1rem;
		padding: 0.55rem 0;
		border-top: 1px solid var(--line);
	}
	small {
		display: block;
		color: var(--ink-3);
	}
	li .input {
		font-variant-numeric: tabular-nums;
	}
	.actions {
		display: grid;
		grid-template-columns: var(--control) auto 7rem var(--control);
		gap: 0.35rem;
	}
	.erase {
		grid-column: 4;
	}
	.short {
		display: none;
	}
	li:last-child {
		padding-bottom: 0;
	}
	.following {
		margin: 0.7rem 0;
	}
	.following > :is(.search, .input) {
		flex: 1 1 14rem;
		width: auto;
	}
	@media (max-width: 56rem) {
		li {
			grid-template-columns: minmax(0, 1fr) 7rem;
		}
		.actions {
			grid-column: 1 / -1;
			grid-template-columns: var(--control) 1fr auto var(--control);
		}
	}
	@media (max-width: 30rem) {
		.actions :global(.lucide-crosshair),
		.long {
			display: none;
		}
		.short {
			display: inline;
		}
		.actions .button:not(.button--icon) {
			padding-inline: 0.5rem;
		}
	}
</style>
