<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import CalendarClock from '@lucide/svelte/icons/calendar-clock';
	import Link from '@lucide/svelte/icons/link';
	import Pause from '@lucide/svelte/icons/pause';
	import Pencil from '@lucide/svelte/icons/pencil';
	import Play from '@lucide/svelte/icons/play';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Search from '@lucide/svelte/icons/search';
	import Trash from '@lucide/svelte/icons/trash-2';
	import FolderSync from '@lucide/svelte/icons/folder-sync';
	import Upload from '@lucide/svelte/icons/upload';
	import X from '@lucide/svelte/icons/x';
	import { page as here } from '$app/state';
	import type { Category, Counts, Moved, RemoteLine, ScanStatus, Summary, Track, Usage } from '#lib/api.ts';
	import { call, get, type Page } from '#lib/client.ts';
	import Air from '#lib/components/Air.svelte';
	import Confirm from '#lib/components/Confirm.svelte';
	import Cover from '#lib/components/Cover.svelte';
	import CoverEditor from '#lib/components/CoverEditor.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import Pager from '#lib/components/Pager.svelte';
	import Periods from '#lib/components/Periods.svelte';
	import RemoteFile from '#lib/components/RemoteFile.svelte';
	import { today } from '#lib/dates.ts';
	import { ALL_CATEGORIES, at, CATEGORIES, clock, count, playable } from '#lib/format.ts';
	import { describe } from '#lib/periods.ts';
	import { rhythm, RHYTHMS } from '#lib/remote.ts';
	import { listening } from '#lib/listening.svelte.ts';
	import { french } from '#lib/messages.ts';
	import { own } from '#lib/station.svelte.ts';
	import { live } from '#lib/live.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	const category = $derived.by<Category>(() => {
		const asked = here.url.searchParams.get('category') as Category;
		return asked in CATEGORIES ? asked : 'music';
	});
	// Each tab keeps its own search and order.
	const fresh = () => ({ search: '', filter: '', sort: 'artist', descending: false, number: 1 });
	const views = $state({ music: fresh(), jingle: fresh(), podcast: fresh(), ad: fresh(), filler: fresh() });
	const view = $derived(views[category]);
	let counts = $state<Counts>();
	let page = $state<Page<Track>>();
	let scan = $state<ScanStatus>();
	let playlists = $state<Summary[]>([]);
	let selected = $state<number[]>([]);
	let edited = $state<Track | null>(null);
	let form = $state({ title: '', artist: '', album: '', genre: '' });
	let timed = $state<Track | null>(null);
	let doomed = $state<{ ids: number[]; name?: string; usage: Usage } | null>(null);
	let sending = $state(false);
	/** The files that come from an address. */
	let remotes = $state<RemoteLine[]>([]);
	let linking = $state(false);
	let source = $state({ url: '', every: null as number | null });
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

	const loadRemotes = async () => (remotes = await get<RemoteLine[]>(own('/remote-files')));
	attempt(loadRemotes);
	$effect(() => {
		if (!remotes.some((remote) => remote.is_busy)) return;
		const timer = setTimeout(
			() =>
				attempt(async () => {
					await loadRemotes();
					if (!remotes.some((remote) => remote.is_busy)) await load();
				}),
			2000
		);
		return () => clearTimeout(timer);
	});
	const remoteOf = (track: Track) => remotes.find((remote) => remote.track_id === track.id);
	const expected = $derived(remotes.filter((remote) => !remote.track_id));

	const look = (remote: RemoteLine) =>
		attempt(async () => {
			await call('POST', own(`/remote-files/${remote.id}/check`));
			await loadRemotes();
		}, 'Vérification lancée.');

	const unlink = (remote: RemoteLine) =>
		attempt(
			async () => {
				await call('DELETE', own(`/remote-files/${remote.id}`));
				await loadRemotes();
			},
			remote.track_id ? 'L’adresse n’est plus suivie. Le fichier reste.' : 'Adresse retirée.'
		);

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
		const remote = remoteOf(track);
		if (remote) source = { url: remote.url, every: remote.every };
	}

	async function save() {
		const remote = remoteOf(edited!);
		// First: an address may be refused.
		if (remote && (remote.url !== source.url || remote.every !== source.every)) {
			await call('PUT', own(`/remote-files/${remote.id}`), source);
			await loadRemotes();
		}
		await call('PATCH', own(`/tracks/${edited!.id}`), form);
		edited = null;
		await load();
	}

	/** Ask before deleting, and tell what would lose the files. */
	const ask = (ids: number[], name?: string) =>
		attempt(async () => {
			const usage = await call<Usage>('POST', own('/library/usage'), { track_ids: ids });
			edited = null;
			doomed = { ids: [...ids], name, usage };
		});

	async function destroy() {
		const { ids } = doomed!;
		const done = ids.length > 1 ? `${count(ids.length, 'fichier')} supprimés.` : 'Fichier supprimé.';
		await attempt(() => call('DELETE', own('/library/files'), { track_ids: ids }), done);
		doomed = null;
		selected = selected.filter((id) => !ids.includes(id));
		await load();
		// The last page may be gone.
		if (page && view.number > page.last_page) view.number = Math.max(page.last_page, 1);
	}

	const quoted = (names: string[]) => names.map((name) => `« ${name} »`).join(', ');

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

	const timezone = $derived(live.now?.station.timezone ?? 'UTC');
	const day = $derived(today(timezone));
	const shown = $derived(page?.data ?? []);
	/** Whether its files have a time to go on air. */
	const timely = $derived(category === 'ad' || category === 'podcast');
	const allShown = $derived(shown.length > 0 && shown.every((track) => selected.includes(track.id)));
	function toggleAll() {
		const ids = shown.map((track) => track.id);
		selected = allShown ? selected.filter((id) => !ids.includes(id)) : [...new Set([...selected, ...ids])];
	}
</script>

{#snippet air(track: Track)}
	<Air {track} {day} onclick={() => (timed = track)} />
{/snippet}

{#snippet column(key: string, name: string, kind = '')}
	<th class={kind} aria-sort={view.sort === key ? (view.descending ? 'descending' : 'ascending') : undefined}>
		<button class="sort" onclick={() => sortBy(key)}>
			{name}{#if view.sort === key}&nbsp;{view.descending ? '↓' : '↑'}{/if}
		</button>
	</th>
{/snippet}

{#snippet hear(track: Track)}
	{const heard = $derived(listening.track?.id === track.id && listening.playing)}
	<button
		class={['button button--quiet button--icon hear', { heard }]}
		disabled={!playable(track)}
		onclick={() => listening.file(track)}
		aria-label="{heard ? 'Mettre en pause' : 'Écouter'} {track.title}"
		title={heard ? 'Mettre en pause' : 'Écouter'}
	>
		{#if heard}<Pause aria-hidden="true" />{:else}<Play aria-hidden="true" />{/if}
	</button>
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
			{#if category === 'podcast'}
				<button class="button" onclick={() => (linking = true)}>
					<Link aria-hidden="true" /> Depuis une adresse
				</button>
			{/if}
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
				data-sveltekit-reset="false"
			>
				{CATEGORIES[name].name}
				{#if counts}<span class="muted">{counts[name].toLocaleString('fr-FR')}</span>{/if}
			</a>
		{/each}
	</nav>

	{#if category === 'filler'}
		<p class="muted">
			Un comblage passe quand il reste moins de 2 minutes avant une interruption ou un créneau à l’heure pile,
			et qu’aucun titre ne tient dans ce temps. Il s’arrête en fondu juste avant. Choisis des instrumentaux de
			2 à 3 minutes.
		</p>
	{/if}

	{#if category === 'podcast' && expected.length}
		<section class="card">
			<h2>Fichiers attendus</h2>
			<ul class="lines">
				{#each expected as remote (remote.id)}
					<li>
						<span class="grow">
							{remote.title ?? remote.url}
							{#if remote.is_busy}<span class="muted">Téléchargement…</span>
							{:else if remote.error}<span class="problem">{french(remote.error)}</span>{/if}
						</span>
						<span class="icons">
							<button
								class="button button--quiet button--icon"
								disabled={remote.is_busy}
								onclick={() => look(remote)}
								aria-label="Réessayer {remote.title ?? remote.url}"
								title="Réessayer"
							>
								<RefreshCw aria-hidden="true" />
							</button>
							<button
								class="button button--quiet button--icon"
								onclick={() => unlink(remote)}
								aria-label="Retirer {remote.title ?? remote.url}"
								title="Retirer"
							>
								<X aria-hidden="true" />
							</button>
						</span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}

	<!-- The same height, so that the list does not move when files are ticked. -->
	{#if selected.length}
		<div class="tools selection" role="group" aria-label="Sélection">
			<span class="many">
				{selected.length.toLocaleString('fr-FR')}
				<span>{selected.length > 1 ? 'sélectionnés' : 'sélectionné'}</span>
			</span>
			{#if category !== 'filler'}
				<select class="input state" aria-label="Ajouter à une playlist" onchange={addTo}>
					<option value="">Ajouter à…</option>
					{#each playlists.filter((playlist) => playlist.category === category) as playlist (playlist.id)}<option
							value={playlist.id}
						>
							{playlist.name}
						</option>{/each}
				</select>
			{/if}
			<select class="input state" aria-label="Déplacer dans une autre catégorie" onchange={moveTo}>
				<option value="">Déplacer dans…</option>
				{#each ALL_CATEGORIES.filter((name) => name !== category) as name (name)}
					<option value={name}>{CATEGORIES[name].name}</option>
				{/each}
			</select>
			<div class="acts">
				<button
					class="button button--quiet button--icon"
					onclick={() => ask(selected)}
					aria-label="Supprimer la sélection"
					title="Supprimer"
				>
					<Trash aria-hidden="true" />
				</button>
				<button
					class="button button--quiet button--icon"
					onclick={() => (selected = [])}
					aria-label="Désélectionner"
					title="Désélectionner"
				>
					<X aria-hidden="true" />
				</button>
			</div>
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
				{#if timely}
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
							{#if category !== 'ad'}{@render column('artist', 'Artiste', 'wide')}{/if}
							{#if timely}<th class="wide">Diffusion</th>{/if}
							{@render column('duration', 'Durée', 'number')}
							<th><span class="sr-only">Actions</span></th>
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
										{@render hear(track)}
										<span class="cover"><Cover cover={track.cover} /></span>
										<span class="name">
											{track.title}
											{#if track.missing}<span class="tag tag--bad">Absent</span>{/if}
											{#if track.error}<span class="tag tag--bad" title={track.error}>Illisible</span>{/if}
											{const remote = $derived(remoteOf(track))}
											{#if remote?.error}
												<span class="tag tag--bad" title={french(remote.error)}>Adresse en panne</span>
											{:else if remote}
												<span class="tag" title="{remote.url} · {rhythm(remote.every)}">Adresse</span>
											{/if}
											{#if timely}<span class="under">{@render air(track)}</span>{/if}
										</span>
									</div>
								</td>
								{#if category !== 'ad'}<td class="wide">{track.artist ?? '–'}</td>{/if}
								{#if timely}<td class="wide air">{@render air(track)}</td>{/if}
								<td class="number">{playable(track) ? clock(track.duration_ms / 1000) : '–'}</td>
								<td>
									<div class="icons">
										{#if timely}
											<button
												class="button button--quiet button--icon wide"
												onclick={() => (timed = track)}
												aria-label="Régler la diffusion de {track.title}"
												title={category === 'ad' ? 'Périodes de diffusion' : 'Dates de diffusion'}
											>
												<CalendarClock aria-hidden="true" />
											</button>
										{/if}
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

{#if edited}
	{const track = $derived(edited!)}
	{const remote = $derived(remoteOf(track))}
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
				{#if remote}
					<Field
						label="Adresse d’origine"
						type="url"
						bind:value={source.url}
						error={errors.url ?? (remote.error ? french(remote.error) : undefined)}
					/>
					<label class="field">
						<span>Vérifier si le fichier a changé</span>
						<select class="input" bind:value={source.every}>
							{#each RHYTHMS as { every, name } (every)}<option value={every}>{name}</option>{/each}
						</select>
						{#if remote.checked_at}
							<small>
								Vérifié le {at(remote.checked_at, timezone, {
									day: 'numeric',
									month: 'long'
								})}{#if remote.changed_at}, dernière version reçue le {at(remote.changed_at, timezone, {
										day: 'numeric',
										month: 'long'
									})}{/if}.
							</small>
						{/if}
					</label>
					<div class="row">
						<button class="button" type="button" disabled={remote.is_busy} onclick={() => look(remote)}>
							<RefreshCw aria-hidden="true" /> Vérifier maintenant
						</button>
						<button class="button" type="button" onclick={() => unlink(remote)}>Ne plus suivre</button>
					</div>
				{/if}
				{#if track.category === 'ad' || track.category === 'podcast'}
					{const ad = $derived(track.category === 'ad')}
					<div class="field periods" role="group" aria-labelledby="periods">
						<span id="periods">{ad ? 'Périodes' : 'Dates'} de diffusion</span>
						{#each track.periods as period, index (index)}
							<p>{describe(period, day)}</p>
						{:else}
							<p class="muted">
								Sans limite : cette {ad ? 'publicité' : 'chronique'} peut passer à tout moment.
							</p>
						{/each}
						<div class="row">
							<button class="button" type="button" onclick={() => (timed = track)}>
								<CalendarClock aria-hidden="true" /> Régler les {ad ? 'périodes' : 'dates'}
							</button>
						</div>
					</div>
				{/if}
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
				<button class="button button--danger" type="button" onclick={() => ask([track.id], track.title)}>
					Supprimer
				</button>
			{/snippet}
		</Form>
	</Dialog>
{/if}

{#if doomed}
	{const { ids, name, usage } = $derived(doomed!)}
	{const many = $derived(ids.length > 1)}
	<Confirm
		title={name ? `Supprimer « ${name} » ?` : `Supprimer ${count(ids.length, 'fichier')} ?`}
		label="Supprimer"
		onconfirm={destroy}
		onclose={() => (doomed = null)}
	>
		<p>
			{many ? 'Les fichiers sont effacés' : 'Le fichier est effacé'} du serveur. Cette suppression est définitive.
		</p>
		{#if usage.playlists.length}
			<p>{many ? 'Ils seront retirés' : 'Il sera retiré'} de : {quoted(usage.playlists)}.</p>
		{/if}
		{#if usage.interruptions.length}
			<p>
				{usage.interruptions.length > 1 ? 'Les interruptions' : 'L’interruption'}
				{quoted(usage.interruptions)}
				{usage.interruptions.length > 1 ? 'perdront' : 'perdra'}
				{many ? 'ces fichiers' : 'ce fichier'}.
			</p>
		{/if}
	</Confirm>
{/if}

{#if linking}
	<RemoteFile
		onclose={() => (linking = false)}
		onsaved={() => {
			linking = false;
			attempt(loadRemotes);
		}}
	/>
{/if}

{#if timed}
	<Periods
		track={timed}
		onclose={() => (timed = null)}
		onsaved={(track) => {
			timed = null;
			if (edited?.id === track.id) edited.periods = track.periods;
			toast(track.category === 'ad' ? 'Périodes enregistrées.' : 'Dates enregistrées.');
			load();
		}}
	/>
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
	td.air {
		width: 15rem;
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
	/* As wide as the card under it, and what it holds is level with what the card holds. */
	.selection {
		--inside: calc(1.2rem + 1px);
		grid-template-columns: minmax(0, 1fr) 11rem 11rem auto;
		margin-block: -0.35rem;
		padding: 0.35rem calc(var(--inside) - (var(--control) - 1.15rem) / 2) 0.35rem var(--inside);
		border-radius: 12px;
		background: var(--accent-wash);
	}
	/* At the end of the line, whatever comes before. */
	.acts {
		grid-column: -2;
		justify-self: end;
		display: flex;
	}
	.many {
		font-weight: 550;
		font-variant-numeric: tabular-nums;
	}
	.tick {
		width: 1.6rem;
	}
	.hear {
		flex: none;
		margin-inline: -0.35rem;
	}
	.heard {
		color: var(--accent) !important;
	}
	.cover {
		flex: none;
	}
	.under {
		display: none;
	}
	.problem {
		display: block;
		font-size: 0.87rem;
		color: var(--critical);
	}
	.periods .button {
		margin-top: 0.2rem;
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
	.details {
		overflow-wrap: anywhere;
		font-size: 0.87rem;
	}
	@media (max-width: 48rem) {
		.wide,
		.cover {
			display: none;
		}
		.under {
			display: block;
		}
		.tools {
			grid-template-columns: minmax(0, 1fr) 9rem;
		}
		/* On one line, so that the list stays where it is. */
		.selection {
			--inside: calc(1rem + 1px);
			grid-template-columns: auto minmax(0, 1fr) minmax(0, 1fr) auto;
			gap: 0.4rem;
		}
		.selection select {
			padding-inline: 0.5rem 1.5rem;
			background-position-x: right 0.35rem;
		}
		.many span {
			display: none;
		}
	}
</style>
