<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { tick } from 'svelte';
	import { beforeNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { InterruptionDetails, Outlook, StationDetails, StepMode, Summary, Track } from '#lib/api.ts';
	import { ApiError, call, get } from '#lib/client.ts';
	import BedVolume from '#lib/components/BedVolume.svelte';
	import Confirm from '#lib/components/Confirm.svelte';
	import Days from '#lib/components/Days.svelte';
	import Field from '#lib/components/Field.svelte';
	import TrackPicker from '#lib/components/TrackPicker.svelte';
	import { ALL_CATEGORIES, CATEGORIES, clock, count, hour, minutes } from '#lib/format.ts';
	import { pageOf, warning } from '#lib/interruptions.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	const LIST = own('/schedule/interruptions');
	/** Nothing in the address of a new one. */
	const id = page.params.id === 'new' ? null : Number(page.params.id);

	type Files = { track: Track | null; intro: Track | null; outro: Track | null; bed: Track | null };
	const blank = (old: InterruptionDetails | null, files: Files, below: number) => ({
		name: old?.name ?? '',
		active: old?.active ?? true,
		public: old?.public ?? true,
		days: [...(old?.days ?? [0, 1, 2, 3, 4, 5, 6])],
		starts: hour(old?.starts_at ?? 9 * 60),
		repeats: !!old?.every,
		every: old?.every ?? 60,
		until: hour(old?.until ?? 18 * 60),
		on_time: old?.on_time ?? true,
		source: old?.ads ? 'ads' : old?.playlist_id ? 'playlist' : 'track',
		playlist_id: old?.playlist_id ?? null,
		/** The longest, in minutes. */
		longest: (old?.max_seconds ?? 120) / 60,
		count: old?.count ?? 1,
		mode: (old?.mode ?? 'shuffle') as StepMode,
		...files,
		// Without a bed, its volume was never chosen.
		bed_below: old?.bed_id ? old.bed_below : below,
		bed_around: old?.bed_around ?? false,
		bed_ahead: old?.bed_ahead ?? 0
	});

	let form = $state(blank(null, { track: null, intro: null, outro: null, bed: null }, 18));
	let playlists = $state<Summary[]>([]);
	/** What the station does with the bed of a new one, in decibels. */
	let usual = $state(18);
	let ready = $state(false);
	let saved = $state('');
	let errors = $state<Record<string, string>>({});
	let busy = $state(false);
	let removing = $state(false);
	let outlook = $state<Outlook>();

	/** When, and what: enough to know whether there is something to play. */
	const draft = $derived({
		days: [...form.days].sort(),
		starts_at: minutes(form.starts),
		every: form.repeats ? form.every : null,
		until: form.repeats ? minutes(form.until) : null,
		track_id: form.source === 'track' ? (form.track?.id ?? null) : null,
		playlist_id: form.source === 'playlist' ? form.playlist_id : null,
		ads: form.source === 'ads',
		max_seconds: form.source === 'ads' ? Math.round(form.longest * 60) : null
	});
	const body = $derived({
		...draft,
		name: form.name,
		active: form.active,
		public: form.public,
		on_time: form.on_time,
		count: form.count,
		mode: form.mode,
		intro_id: form.intro?.id ?? null,
		outro_id: form.outro?.id ?? null,
		bed_id: form.bed?.id ?? null,
		bed_below: form.bed_below,
		bed_around: form.bed_around,
		bed_ahead: form.bed_ahead ?? 0
	});
	const title = $derived(form.name || (id ? 'Interruption' : 'Nouvelle interruption'));
	const changed = $derived(ready && JSON.stringify(body) !== saved);

	attempt(async () => {
		const [old, lists, station] = await Promise.all([
			id ? get<InterruptionDetails>(own(`/interruptions/${id}`)) : null,
			get<Summary[]>(own('/playlists')),
			get<StationDetails>(own(''))
		]);
		const file = async (id?: number | null) => (id ? get<Track>(own(`/tracks/${id}`)) : null);
		const [track, intro, outro, bed] = await Promise.all(
			[old?.track_id, old?.intro_id, old?.outro_id, old?.bed_id].map(file)
		);
		playlists = lists;
		usual = station.bed_below;
		form = blank(old, { track: track!, intro: intro!, outro: outro!, bed: bed! }, usual);
		saved = JSON.stringify(body);
		ready = true;
	});

	const groups = $derived(
		ALL_CATEGORIES.map((category) => ({
			name: CATEGORIES[category].name,
			playlists: playlists.filter((playlist) => playlist.category === category)
		})).filter((group) => group.playlists.length)
	);

	/** The same draft is asked once: the rest of the form does not change the answer. */
	const asked = $derived(JSON.stringify(draft));
	$effect(() => {
		const body: typeof draft = JSON.parse(asked);
		outlook = undefined;
		if ((!body.track_id && !body.playlist_id && !body.ads) || !body.days.length) return;
		let current = true;
		const timer = setTimeout(() => {
			// A form half filled is not an error yet.
			call<Outlook>('POST', own('/interruptions/preview'), body)
				.then((answer) => current && (outlook = answer))
				.catch(() => {});
		}, 250);
		return () => {
			current = false;
			clearTimeout(timer);
		};
	});
	const alarm = $derived(outlook && warning(outlook, draft.ads));

	const lasts = ({ duration_ms, points }: Track) => (points.end ?? duration_ms) - (points.start ?? 0);
	type Part = { name: string; what: string; over: boolean; lasts: number | null };
	/** What is heard, in order. Without a duration, nobody knows when what follows starts. */
	const parts = $derived.by(() => {
		const { source, track, intro, outro, bed, bed_around, bed_ahead } = form;
		const all: Part[] = [];
		const alone = bed && bed_ahead > 0;
		const lead = { name: 'Fond seul', what: bed?.title ?? '', over: false, lasts: bed_ahead * 1000 };
		if (alone && (bed_around || !intro)) all.push(lead);
		if (intro) all.push({ name: 'Intro', what: intro.title, over: !!bed && bed_around, lasts: lasts(intro) });
		if (alone && !bed_around && intro) all.push(lead);
		if (source === 'track') {
			const what = track?.title ?? 'à choisir';
			all.push({ name: 'Fichier', what, over: !!bed, lasts: track && lasts(track) });
		} else if (source === 'ads') {
			const next = outlook?.page;
			const what = next?.ads.join(', ') ?? `${clock(form.longest * 60)} au plus`;
			all.push({ name: 'Publicités', what, over: !!bed, lasts: next?.duration_ms ?? null });
		} else {
			const list = playlists.find(({ id }) => id === form.playlist_id)?.name ?? 'à choisir';
			all.push({ name: count(form.count || 0, 'fichier'), what: list, over: !!bed, lasts: null });
		}
		if (outro) all.push({ name: 'Extro', what: outro.title, over: !!bed && bed_around, lasts: lasts(outro) });
		let at: number | null = 0;
		return all.map((part) => {
			const starts = at;
			at = at === null || part.lasts === null ? null : at + part.lasts;
			return { ...part, starts };
		});
	});

	async function save(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		errors = {};
		try {
			await (id ? call('PUT', own(`/interruptions/${id}`), body) : call('POST', own('/interruptions'), body));
			saved = JSON.stringify(body);
			toast('Interruption enregistrée.');
			await goto(LIST);
		} catch (error) {
			if (error instanceof ApiError) errors = error.fields;
			toast(error instanceof Error ? error.message : String(error), true);
			await tick();
			document.querySelector<HTMLElement>('.page :is([aria-invalid="true"], [data-invalid])')?.focus();
		} finally {
			busy = false;
		}
	}

	const remove = () =>
		attempt(async () => {
			await call('DELETE', own(`/interruptions/${id}`));
			ready = false;
			await goto(LIST);
		}, 'Interruption supprimée.');

	beforeNavigate(({ cancel, type }) => {
		if (changed && !busy && (type === 'leave' || !confirm('Quitter sans enregistrer l’interruption ?')))
			cancel();
	});
</script>

<svelte:head><title>{title} · Fadrcast</title></svelte:head>

<form class="page" onsubmit={save} novalidate>
	<header class="page-head">
		<div>
			<a class="back" href={LIST}><Icon name="chevron_left" />Interruptions</a>
			<h1>{title}</h1>
		</div>
		<div class="row">
			{#if changed}<span class="muted unsaved">Non enregistrée</span>{/if}
			{#if id && ready}
				<button class="button button--danger" type="button" onclick={() => (removing = true)}>
					<Icon name="delete" /> Supprimer
				</button>
			{/if}
			<button class="button button--primary" disabled={!changed || busy}>
				<Icon name="save" />
				{busy ? 'Un instant…' : 'Enregistrer'}
			</button>
		</div>
	</header>

	{#if ready}
		<div class="columns">
			<div class="main">
				<section class="card">
					<h2>Quand</h2>
					<div class="two">
						<Field label="Nom" placeholder="Flash de 9 h" bind:value={form.name} error={errors.name} />
						<Days bind:value={form.days} error={errors.days && 'Choisis au moins un jour.'} />
						<div class="times">
							<Field label="Heure" type="time" bind:value={form.starts} error={errors.starts_at} />
							<label class="check level">
								<input type="checkbox" bind:checked={form.repeats} /><span>Répéter</span>
							</label>
							{#if form.repeats}
								<Field
									label="Toutes les (min)"
									type="number"
									min="1"
									max="1440"
									bind:value={form.every}
									error={errors.every}
								/>
								<Field label="Jusqu’à" type="time" bind:value={form.until} error={errors.until} />
							{/if}
						</div>
						<fieldset>
							<legend>Départ</legend>
							<label class="check">
								<input type="radio" bind:group={form.on_time} value={true} />
								<span>
									À l’heure pile
									<small class="muted">Le titre en cours est coupé, et n’est pas repris.</small>
								</span>
							</label>
							<label class="check">
								<input type="radio" bind:group={form.on_time} value={false} />
								<span>À la fin du titre en cours</span>
							</label>
						</fieldset>
					</div>
				</section>

				<section class="card">
					<h2>À diffuser</h2>
					<div class="two">
						<label class="field">
							<span>Contenu</span>
							<select class="input" bind:value={form.source}>
								<option value="track">Un fichier</option>
								<option value="playlist">Des fichiers d’une playlist</option>
								<option value="ads">Les publicités du moment</option>
							</select>
						</label>
						{#if form.source === 'track'}
							<TrackPicker
								label="Fichier"
								category="podcast"
								bind:value={form.track}
								error={errors.track_id && 'Choisis un fichier.'}
							/>
						{:else if form.source === 'ads'}
							<Field
								label="Durée maximale des publicités (min)"
								type="number"
								min="0.5"
								max="60"
								step="0.5"
								bind:value={form.longest}
								error={errors.max_seconds}
								hint="L’intro et l’extro s’y ajoutent. La publicité la moins récemment diffusée passe d’abord."
							/>
						{:else}
							<label class="field">
								<span>Playlist</span>
								<select
									class="input"
									bind:value={form.playlist_id}
									aria-invalid={!!(errors.playlist_id ?? errors.track_id)}
								>
									{#each groups as group (group.name)}
										<optgroup label={group.name}>
											{#each group.playlists as { id, name } (id)}<option value={id}>{name}</option>{/each}
										</optgroup>
									{/each}
								</select>
								{#if errors.playlist_id ?? errors.track_id}
									<span class="error" role="alert">{errors.playlist_id ?? 'Choisis une playlist.'}</span>
								{/if}
							</label>
							<Field
								label="Nombre de fichiers"
								type="number"
								min="1"
								max="100"
								bind:value={form.count}
								error={errors.count}
							/>
							<label class="field">
								<span>Ordre</span>
								<select class="input" bind:value={form.mode}>
									<option value="shuffle">Au hasard</option>
									<option value="sequential">Dans l’ordre</option>
									<option value="latest">Le plus récent</option>
								</select>
							</label>
						{/if}
						{#if form.source === 'ads' && outlook?.page}
							<p class="next wide">
								<strong>Au prochain passage</strong>
								<span>{pageOf(outlook.page)}</span>
								<small class="muted">Si rien ne change d’ici là.</small>
							</p>
						{/if}
						{#if form.source === 'ads' && outlook?.too_long.length}
							<p class="alarm wide">Trop longues pour cette durée : {outlook.too_long.join(', ')}.</p>
						{/if}
						{#if alarm}<p class="alarm wide" role="status">{alarm}</p>{/if}
						<TrackPicker
							label="Intro (facultative)"
							category="jingle"
							optional
							bind:value={form.intro}
							error={errors.intro_id}
						/>
						<TrackPicker
							label="Extro (facultative)"
							category="jingle"
							optional
							bind:value={form.outro}
							error={errors.outro_id}
						/>
					</div>
				</section>

				<section class="card">
					<h2>Fond sonore</h2>
					<p class="muted">Un fichier joué en boucle sous les voix, jusqu’à la fin du contenu.</p>
					<div class="two">
						<TrackPicker
							label="Fichier du fond (facultatif)"
							category="jingle"
							optional
							bind:value={form.bed}
							error={errors.bed_id}
						/>
						{#if form.bed}
							<div class="volume">
								<BedVolume bind:value={form.bed_below} error={errors.bed_below} />
								{#if form.bed_below !== usual}
									<button class="button" type="button" onclick={() => (form.bed_below = usual)}>
										<Icon name="restart_alt" /> Reprendre celui de la station ({usual} dB)
									</button>
								{/if}
							</div>
							<Field
								label="Avance du fond (s)"
								type="number"
								min="0"
								max="30"
								step="0.5"
								bind:value={form.bed_ahead}
								error={errors.bed_ahead}
								hint={form.intro && form.bed_around
									? 'Le fond joue seul ce temps-là, puis l’intro commence.'
									: 'Le fond joue seul ce temps-là, puis le contenu commence.'}
							/>
							{#if form.intro || form.outro}
								<label class="check level">
									<input type="checkbox" bind:checked={form.bed_around} />
									<span>Aussi sous l’intro et l’extro</span>
								</label>
							{/if}
						{/if}
					</div>
				</section>
			</div>

			<aside>
				<section class="card">
					<h2>Déroulé</h2>
					<ol>
						{#each parts as part, index (index)}
							<li>
								<span class="what">
									{part.name}
									<small>{part.what}</small>
									{#if part.over}<small>sur le fond</small>{/if}
								</span>
								<span class="number">{part.starts === null ? '–' : clock(part.starts / 1000)}</span>
							</li>
						{/each}
					</ol>
				</section>
				<section class="card options">
					<h2>Options</h2>
					<label class="check">
						<input type="checkbox" bind:checked={form.active} />
						<span>Active <small class="muted">Décoche pour la mettre en pause.</small></span>
					</label>
					<label class="check">
						<input type="checkbox" bind:checked={form.public} />
						<span>
							Visible dans l’API publique
							<small class="muted">
								Décoche pour la retirer du planning donné aux sites. Elle passe quand même.
							</small>
						</span>
					</label>
				</section>
			</aside>
		</div>
	{/if}
</form>

{#if removing}
	<Confirm
		title="Supprimer l’interruption"
		label="Supprimer"
		onconfirm={remove}
		onclose={() => (removing = false)}
	>
		<p>« {form.name} » ne passera plus. Ses fichiers restent dans la bibliothèque.</p>
	</Confirm>
{/if}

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
	aside {
		position: sticky;
		top: calc(var(--menu) + 1.2rem);
	}
	.two {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		align-items: start;
		gap: 1.1rem 2rem;
	}
	.wide {
		grid-column: 1 / -1;
	}
	.times {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		align-items: start;
		gap: 0.8rem;
	}
	/* Level with the fields, which have their names above them. */
	.level {
		align-items: center;
		min-height: var(--control);
		margin-top: 1.6rem;
	}
	.level input {
		margin: 0;
	}
	fieldset {
		display: grid;
		gap: 0.4rem;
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
	.volume {
		display: grid;
		justify-items: start;
		gap: 0.6rem;
	}
	.volume > :global(.field) {
		width: 100%;
	}
	.next,
	.alarm {
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius);
		overflow-wrap: anywhere;
	}
	.next {
		display: grid;
		background: var(--sunken);
	}
	.next small {
		color: var(--ink-2);
	}
	.alarm {
		background: var(--critical-wash);
		color: var(--critical);
	}
	.unsaved {
		font-size: 0.87rem;
	}
	li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.6rem;
		padding: 0.5rem 0;
		border-top: 1px solid var(--line);
	}
	li:first-child {
		padding-top: 0;
		border-top: 0;
	}
	li:last-child {
		padding-bottom: 0;
	}
	.what {
		overflow-wrap: anywhere;
	}
	li small {
		display: block;
		color: var(--ink-3);
		font-size: 0.87rem;
	}
	.options {
		display: grid;
		gap: 0.6rem;
	}
	.options h2 {
		margin-bottom: 0.1rem;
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
	@media (max-width: 48rem) {
		.two {
			grid-template-columns: minmax(0, 1fr);
		}
		.two > .level {
			margin-top: 0;
		}
	}
</style>
