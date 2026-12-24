<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Pencil from '@lucide/svelte/icons/pencil';
	import Search from '@lucide/svelte/icons/search';
	import FolderSync from '@lucide/svelte/icons/folder-sync';
	import Upload from '@lucide/svelte/icons/upload';
	import X from '@lucide/svelte/icons/x';
	import { page as here } from '$app/state';
	import type { Category, Counts, Moved, ScanStatus, Summary, Track } from '#lib/api.ts';
	import { call, get, type Page } from '#lib/client.ts';
	import Cover from '#lib/components/Cover.svelte';
	import CoverEditor from '#lib/components/CoverEditor.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import Pager from '#lib/components/Pager.svelte';
	import Periods from '#lib/components/Periods.svelte';
	import { today } from '#lib/dates.ts';
	import { ALL_CATEGORIES, CATEGORIES, clock, count, playable } from '#lib/format.ts';
	import { adState, describe } from '#lib/periods.ts';
	import { own } from '#lib/station.svelte.ts';
	import { live } from '#lib/live.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	const category = $derived.by<Category>(() => {
		const asked = here.url.searchParams.get('category') as Category;
		return asked in CATEGORIES ? asked : 'music';
	});
	// Each tab keeps its own search and order.
	const fresh = () => ({ search: '', filter: '', sort: 'artist', descending: false, number: 1 });
	const views = $state({ music: fresh(), jingle: fresh(), podcast: fresh(), ad: fresh() });
	const view = $derived(views[category]);
	let counts = $state<Counts>();
	let page = $state<Page<Track>>();
	let scan = $state<ScanStatus>();
	let playlists = $state<Summary[]>([]);
	let selected = $state<number[]>([]);
	let edited = $state<Track | null>(null);
	let form = $state({ title: '', artist: '', album: '', genre: '' });
	let timed = $state<Track | null>(null);
	let sending = $state(false);
	let picker = $state<HTMLInputElement>();
	let request = 0;

	async function load() {
		const mine = ++request;
		const { search, filter, sort, descending, number } = view;
		const query = new URLSearchParams({
			category,
			page: String(number),
			sort,
			descending: String(descending)
		});
		if (search.trim()) query.set('search', search.trim());
		if (filter) query.set('state', filter);
		await attempt(async () => {
			const answers = await Promise.all([
				get<Page<Track>>(own(`/tracks?${query}`)),
				get<Counts>(own('/library/categories'))
			]);
			// A slower, older answer must not replace a newer one.
			if (mine === request) [page, counts] = answers;
		});
	}

	$effect(() => {
		void [category, ...Object.values(view)];
		// Not `page` itself: each answer would ask for the next one.
		const timer = setTimeout(load, request ? 200 : 0);
		return () => clearTimeout(timer);
	});

	$effect(() => {
		void category;
		selected = [];
		page = undefined;
	});

	const loadPlaylists = async () => (playlists = await get<Summary[]>(own('/playlists')));
	attempt(loadPlaylists);

	async function follow() {
		scan = await get<ScanStatus>(own('/library/scan'));
		while (scan.running) {
			await new Promise((resolve) => setTimeout(resolve, 1000));
			scan = await get<ScanStatus>(own('/library/scan'));
			if (!scan.running) await load();
		}
	}
	attempt(follow);

	const rescan = () =>
		attempt(async () => {
			await call('POST', own('/library/scan'));
			await follow();
			if (!scan) return;
			if (scan.message) return toast(`Analyse interrompue : ${scan.message}`, true);
			const changes = [
				scan.added && `${scan.added} de plus`,
				scan.updated && `${scan.updated} modifiés`,
				scan.moved && `${scan.moved} déplacés`,
				scan.missing && `${scan.missing} absents`
			].filter(Boolean);
			toast(
				changes.length ? `Analyse terminée : ${changes.join(', ')}.` : 'Rien n’a changé dans le dossier.'
			);
		});

	async function send(files: FileList | null | undefined) {
		if (!files?.length) return;
		sending = true;
		const body = new FormData();
		body.append('category', category);
		for (const file of files) body.append('files[]', file);
		await attempt(() => call('POST', own('/library/files'), body), 'Fichiers reçus.');
		sending = false;
		if (picker) picker.value = '';
		// Even after a refusal, the other files were received.
		await attempt(follow);
		await load();
	}

	function edit(track: Track) {
		edited = track;
		form = {
			title: track.title,
			artist: track.artist ?? '',
			album: track.album ?? '',
			genre: track.genre ?? ''
		};
	}

	async function save() {
		await call('PATCH', own(`/tracks/${edited!.id}`), form);
		edited = null;
		await load();
	}

	const forget = (track: Track) =>
		attempt(async () => {
			await call('DELETE', own(`/tracks/${track.id}`));
			edited = null;
			await load();
		}, 'Fichier oublié.');

	async function addTo(event: Event & { currentTarget: HTMLSelectElement }) {
		const id = event.currentTarget.value;
		event.currentTarget.value = '';
		if (!id) return;
		const name = playlists.find((playlist) => String(playlist.id) === id)?.name;
		if (
			await attempt(
				() => call('POST', own(`/playlists/${id}/tracks`), { track_ids: selected }),
				`Sélection ajoutée à « ${name} ».`
			)
		)
			selected = [];
	}

	async function moveTo(event: Event & { currentTarget: HTMLSelectElement }) {
		const target = event.currentTarget.value as Category;
		event.currentTarget.value = '';
		if (!target) return;
		await attempt(async () => {
			const body = { track_ids: selected, category: target };
			const { playlists } = await call<Moved>('PUT', own('/library/categories'), body);
			const left = playlists.length ? ` Retiré de ${playlists.map((name) => `« ${name} »`).join(', ')}.` : '';
			toast(`Sélection déplacée dans « ${CATEGORIES[target].name} ».${left}`);
			selected = [];
			view.number = 1;
			await load();
		});
	}

	function sortBy(column: string) {
		view.descending = view.sort === column && !view.descending;
		view.sort = column;
		view.number = 1;
	}

	const STATES = { current: 'En cours', upcoming: 'À venir', over: 'Terminée' };
	const day = $derived(today(live.now?.station.timezone ?? 'UTC'));
	const shown = $derived(page?.data ?? []);
	const allShown = $derived(shown.length > 0 && shown.every((track) => selected.includes(track.id)));
	function toggleAll() {
		const ids = shown.map((track) => track.id);
		selected = allShown ? selected.filter((id) => !ids.includes(id)) : [...new Set([...selected, ...ids])];
	}
</script>

{#snippet column(key: string, name: string, kind = '')}
	<th class={kind} aria-sort={view.sort === key ? (view.descending ? 'descending' : 'ascending') : undefined}>
		<button class="sort" onclick={() => sortBy(key)}>
			{name}{#if view.sort === key}&nbsp;{view.descending ? '↓' : '↑'}{/if}
		</button>
	</th>
{/snippet}

<svelte:head><title>Bibliothèque · Fadrcast</title></svelte:head>
<svelte:window
	ondragover={(event) => event.dataTransfer?.types.includes('Files') && event.preventDefault()}
	ondrop={(event) => {
		if (!event.dataTransfer?.files.length) return;
		event.preventDefault();
		send(event.dataTransfer.files);
	}}
/>

<div class="page">
	<header class="page-head">
		<h1>Bibliothèque</h1>
		<div class="row">
			<button class="button" onclick={rescan} disabled={scan?.running}>
				<FolderSync aria-hidden="true" />
				{scan?.running ? 'Analyse en cours…' : 'Analyser le dossier'}
			</button>
			<button class="button button--primary" onclick={() => picker?.click()} disabled={sending}>
				<Upload aria-hidden="true" />
				{sending ? 'Envoi en cours…' : 'Ajouter des fichiers'}
			</button>
			<input
				bind:this={picker}
				type="file"
				accept="audio/*"
				multiple
				hidden
				onchange={(event) => send(event.currentTarget.files)}
			/>
		</div>
	</header>

	{#if scan?.running && scan.total}
		<div>
			<progress value={scan.done} max={scan.total}></progress>
			<p class="muted">{scan.done} fichiers lus sur {scan.total}</p>
		</div>
	{/if}

	<nav class="tabs" aria-label="Catégories">
		{#each ALL_CATEGORIES as name (name)}
			<a
				href="?category={name}"
				aria-current={name === category ? 'page' : undefined}
				data-sveltekit-noscroll
			>
				{CATEGORIES[name].name}
				{#if counts}<span class="muted">{counts[name].toLocaleString('fr-FR')}</span>{/if}
			</a>
		{/each}
	</nav>

	<!-- The same height, so that the list does not move when files are ticked. -->
	{#if selected.length}
		<div class="tools selection" role="group" aria-label="Sélection">
			<span class="many">{count(selected.length, 'sélectionné')}</span>
			<select class="input state" aria-label="Ajouter à une playlist" onchange={addTo}>
				<option value="">Ajouter à…</option>
				{#each playlists.filter((playlist) => playlist.category === category) as playlist (playlist.id)}<option
						value={playlist.id}
					>
						{playlist.name}
					</option>{/each}
			</select>
			<select class="input state" aria-label="Déplacer dans une autre catégorie" onchange={moveTo}>
				<option value="">Déplacer dans…</option>
				{#each ALL_CATEGORIES.filter((name) => name !== category) as name (name)}
					<option value={name}>{CATEGORIES[name].name}</option>
				{/each}
			</select>
			<button
				class="button button--quiet button--icon"
				onclick={() => (selected = [])}
				aria-label="Désélectionner"
				title="Désélectionner"
			>
				<X aria-hidden="true" />
			</button>
		</div>
	{:else}
		<div class="tools">
			<div class="search">
				<Search aria-hidden="true" />
				<input
					class="input"
					type="search"
					placeholder="Titre, artiste, album ou fichier"
					aria-label="Rechercher"
					bind:value={view.search}
					oninput={() => (view.number = 1)}
				/>
			</div>
			<select
				class="input state"
				aria-label="Filtrer"
				bind:value={view.filter}
				onchange={() => (view.number = 1)}
			>
				<option value="">Tous les fichiers</option>
				<option value="missing">Fichiers absents</option>
				<option value="error">Fichiers illisibles</option>
				{#if category === 'ad'}
					<option value="current">En cours</option>
					<option value="upcoming">À venir</option>
					<option value="over">Terminées</option>
				{/if}
			</select>
		</div>
	{/if}

	<section class="card">
		{#if page && shown.length}
			<div class="table-wrap">
				<table class="table">
					<thead>
						<tr>
							<th class="tick">
								<input
									type="checkbox"
									aria-label="Tout sélectionner"
									checked={allShown}
									onchange={toggleAll}
								/>
							</th>
							{@render column('title', 'Titre')}
							{#if category === 'ad'}
								<th>Diffusion</th>
							{:else}
								{@render column('artist', 'Artiste', 'wide')}
							{/if}
							<th class="wide">Fichier</th>
							{@render column('duration', 'Durée', 'number')}
							<th><span class="sr-only">Modifier</span></th>
						</tr>
					</thead>
					<tbody>
						{#each shown as track (track.id)}
							<tr>
								<td>
									<input
										type="checkbox"
										aria-label="Sélectionner {track.title}"
										value={track.id}
										bind:group={selected}
									/>
								</td>
								<td>
									<div class="title">
										<Cover cover={track.cover} />
										<span class="name">
											{track.title}
											{#if track.missing}<span class="tag tag--bad">Absent</span>{/if}
											{#if track.error}<span class="tag tag--bad" title={track.error}>Illisible</span>{/if}
										</span>
									</div>
								</td>
								{#if category === 'ad'}
									{const state = $derived(adState(track.periods, day))}
									<td>
										<button
											class="air"
											onclick={() => (timed = track)}
											aria-label="Diffusion de {track.title}"
										>
											<span class={['tag', `tag--${state}`]}>{STATES[state]}</span>
											{#each track.periods as period, index (index)}
												<span class="muted">{describe(period, day)}</span>
											{/each}
										</button>
									</td>
								{:else}
									<td class="wide">{track.artist ?? '–'}</td>
								{/if}
								<td class="wide path muted" title={track.path}>{track.path}</td>
								<td class="number">{playable(track) ? clock(track.duration_ms / 1000) : '–'}</td>
								<td>
									<div class="icons">
										<button
											class="button button--quiet button--icon"
											onclick={() => edit(track)}
											aria-label="Modifier {track.title}"
											title="Modifier"
										>
											<Pencil aria-hidden="true" />
										</button>
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<Pager total={count(page.total, 'fichier')} last={page.last_page} bind:number={view.number} />
		{:else if page}
			<p class="empty">
				{#if view.search || view.filter}
					Aucun fichier ne correspond.
				{:else}
					Rien ici. Ajoute des fichiers, dépose-les dans cette fenêtre, ou copie-les sur le serveur dans le
					sous-dossier <code>{CATEGORIES[category].folder}</code> de la radio.
				{/if}
			</p>
		{/if}
	</section>
</div>

{#if timed}
	<Periods
		track={timed}
		onclose={() => (timed = null)}
		onsaved={() => {
			timed = null;
			toast('Diffusion enregistrée.');
			load();
		}}
	/>
{/if}

{#if edited}
	{const track = $derived(edited!)}
	<Dialog title="Modifier la fiche" onclose={() => (edited = null)}>
		<Form submit={save} label="Enregistrer">
			{#snippet children({ errors })}
				<CoverEditor
					bind:cover={track.cover}
					url={own(`/tracks/${track.id}/cover`)}
					hint="Le fichier audio n’est pas modifié."
				/>
				<Field label="Titre" bind:value={form.title} error={errors.title} />
				<Field label="Artiste" bind:value={form.artist} error={errors.artist} />
				<Field label="Album" bind:value={form.album} error={errors.album} />
				<Field label="Genre" bind:value={form.genre} error={errors.genre} />
				<p class="muted details">
					{track.path}{#if track.loudness !== null}<br />Volume mesuré : {track.loudness.toLocaleString(
							'fr-FR',
							{
								maximumFractionDigits: 1
							}
						)} LUFS{/if}{#if track.error}<br />Illisible : {track.error}{/if}
				</p>
			{/snippet}
			{#snippet extra()}
				{#if playable(track)}
					<a class="button" href={own(`/library/${track.id}`)}>Points de mixage</a>
				{/if}
				{#if track.missing}
					<button class="button button--danger" type="button" onclick={() => forget(track)}>
						Oublier ce fichier
					</button>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{/if}

<style>
	.sort {
		padding: 0;
		border: 0;
		background: none;
		font: inherit;
		color: inherit;
		cursor: pointer;
	}
	.sort:hover {
		color: var(--ink);
	}
	.air {
		display: grid;
		justify-items: start;
		gap: 0.15rem;
		padding: 0;
		border: 0;
		background: none;
		font: inherit;
		font-size: 0.87rem;
		text-align: left;
		cursor: pointer;
	}
	.air:hover .muted {
		text-decoration: underline;
	}
	.tag--current {
		color: var(--good);
	}
	progress {
		width: 100%;
	}
	.tools {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.6rem;
	}
	.selection {
		grid-template-columns: minmax(0, 1fr) 11rem 11rem auto;
		margin: -0.35rem -0.6rem;
		padding: 0.35rem 0.6rem;
		border-radius: 12px;
		background: var(--accent-wash);
	}
	.many {
		font-weight: 550;
		font-variant-numeric: tabular-nums;
	}
	.tick {
		width: 1.6rem;
	}
	.name {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.title {
		display: flex;
		align-items: center;
		gap: 0.7rem;
	}
	.path {
		max-width: 18rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.details {
		overflow-wrap: anywhere;
		font-size: 0.87rem;
	}
	@media (max-width: 48rem) {
		.wide,
		.air .muted {
			display: none;
		}
		.tools {
			grid-template-columns: minmax(0, 1fr) 9rem;
		}
		.selection {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.selection :global(.button) {
			grid-area: 1 / 2;
		}
		.selection select {
			grid-column: 1 / -1;
		}
	}
</style>
