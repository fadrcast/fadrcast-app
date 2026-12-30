<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Pencil from '@lucide/svelte/icons/pencil';
	import Plus from '@lucide/svelte/icons/plus';
	import Trash from '@lucide/svelte/icons/trash-2';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { ClockDetails, Dj, InterruptionDetails, StationDetails, Variety } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import { shortages } from '#lib/clocks.ts';
	import AccessKeys from '#lib/components/AccessKeys.svelte';
	import BedVolume from '#lib/components/BedVolume.svelte';
	import Confirm from '#lib/components/Confirm.svelte';
	import Copy from '#lib/components/Copy.svelte';
	import CoverEditor from '#lib/components/CoverEditor.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Directory from '#lib/components/Directory.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import GeoBlocking from '#lib/components/GeoBlocking.svelte';
	import Shortages from '#lib/components/Shortages.svelte';
	import StandbySound from '#lib/components/StandbySound.svelte';
	import { countries } from '#lib/countries.ts';
	import { at, length } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { current, own, reload } from '#lib/station.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	const timezones = Intl.supportedValuesOf('timeZone');

	const views = {
		station: 'Station',
		broadcast: 'Diffusion',
		countries: 'Pays',
		djs: 'DJ',
		directory: 'Annuaires',
		api: 'API',
		assistant: 'Assistant IA'
	};
	const view = $derived.by<keyof typeof views>(() => {
		const asked = page.url.searchParams.get('view') as keyof typeof views;
		return asked in views ? asked : 'station';
	});

	let station = $state<StationDetails>();
	const api = $derived(`${location.origin}/api/v1/stations/${station?.id}`);
	let clocks = $state<ClockDetails[]>([]);
	let interruptions = $state<InterruptionDetails[]>([]);
	let varieties = $state<Variety[]>([]);
	/** What has too little music for the gaps, as they are being typed. */
	const short = $derived.by(() => {
		if (!station) return [];
		const gaps = station;
		const all = clocks.flatMap(({ name, steps, duration_ms }) => {
			const playlist = (id: number) => steps.find((step) => step.playlist_id === id)?.playlist ?? '';
			// An empty clock plays the library: it is counted once, below.
			const list = duration_ms ? shortages(gaps, varieties, steps, duration_ms, playlist) : [];
			return list.map((line) => `Clock ${name}, ${line}`);
		});
		return gaps.clock_id ? all : [...shortages(gaps, varieties), ...all];
	});
	const lasting = (gap: number | null) =>
		gap
			? (gap < 60 ? '' : `Soit ${length(gap * 60_000)}. `) + '0 = pas d’écart imposé.'
			: 'Pas d’écart imposé.';
	/** Those whose bed plays at another volume. */
	const others = $derived(
		interruptions.filter(({ bed_id, bed_below }) => bed_id && bed_below !== station?.bed_below)
	);
	let applied = $state(false);
	let djs = $state<Dj[]>([]);
	type NewDj = { id: number | null; name: string; username: string; password: string; enabled: boolean };
	let dj = $state<NewDj | null>(null);
	let removing = $state<Dj | null>(null);
	let deleting = $state(false);

	const loadDjs = async () => (djs = await get<Dj[]>(own('/djs')));
	attempt(async () => {
		if (!current.managed) return;
		[station, clocks, interruptions, varieties] = await Promise.all([
			get<StationDetails>(own('')),
			get<ClockDetails[]>(own('/clocks')),
			get<InterruptionDetails[]>(own('/interruptions')),
			get<Variety[]>(own('/library/variety')),
			loadDjs()
		]);
	});

	/** Each tab sends its own fields: what is being edited in the other one stays. */
	async function saveStation() {
		const { name, timezone, directory } = station!;
		const { website, genres, country, languages } = directory;
		const body = { name, timezone, website, genres, country, languages };
		const saved = await call<StationDetails>('PATCH', own(''), body);
		Object.assign(station!, {
			name: saved.name,
			timezone: saved.timezone,
			directory: saved.directory
		});
		await reload();
		toast('Réglages enregistrés.');
	}

	async function saveBroadcast() {
		const { mount, clock_id, crossfade, normalize, bed_below, artist_gap, title_gap } = station!;
		const apply_bed = applied && others.length > 0;
		const gaps = { artist_gap: artist_gap || 0, title_gap: title_gap || 0 };
		const body = { mount, clock_id, crossfade, normalize, bed_below, apply_bed, ...gaps };
		const saved = await call<StationDetails>('PATCH', own(''), body);
		applied = false;
		if (apply_bed) interruptions = await get<InterruptionDetails[]>(own('/interruptions'));
		const { name, timezone, directory } = station!;
		station = { ...saved, name, timezone, directory };
		await reload();
		toast('Réglages enregistrés. Ils s’appliquent au prochain morceau.');
	}

	/** An empty password means: keep the current one. */
	async function saveDj() {
		const { id, name, username, enabled, password } = dj!;
		const body = { name, username, enabled, ...(password || !id ? { password } : {}) };
		await (id ? call('PATCH', own(`/djs/${id}`), body) : call('POST', own('/djs'), body));
		dj = null;
		await loadDjs();
	}

	const removeDj = () =>
		attempt(async () => {
			await call('DELETE', own(`/djs/${removing!.id}`));
			removing = null;
			await loadDjs();
		}, 'DJ supprimé.');

	const destroy = () =>
		attempt(async () => {
			await call('DELETE', own(''));
			await goto('/teams');
			await reload();
		}, 'Station supprimée.');
</script>

<svelte:head><title>Réglages · Fadrcast</title></svelte:head>

<div class="page">
	<h1>Réglages</h1>

	{#if !current.managed}
		<p class="muted">Ces réglages sont réservés aux administrateurs de l’équipe.</p>
	{:else if station}
		<nav class="tabs" aria-label="Réglages">
			{#each Object.entries(views) as [key, name] (key)}
				<a href="?view={key}" aria-current={key === view ? 'page' : undefined} data-sveltekit-reset="false">
					{name}
				</a>
			{/each}
		</nav>

		{#if view === 'station'}
			<section class="card">
				<Form submit={saveStation} label="Enregistrer">
					{#snippet children({ errors })}
						{#if station}
							<h2>Station</h2>
							<div class="two">
								<Field label="Nom" bind:value={station.name} error={errors.name} />
								<Field
									label="Fuseau horaire"
									list="timezones"
									bind:value={station.timezone}
									error={errors.timezone}
									hint="Le planning suit cette heure."
								/>
								<datalist id="timezones">
									{#each timezones as zone (zone)}<option value={zone}></option>{/each}
								</datalist>
								<Field
									label="Site web"
									type="url"
									placeholder="https://"
									bind:value={station.directory.website}
									error={errors.website}
								/>
								<Field
									label="Genres"
									bind:value={station.directory.genres}
									error={errors.genres}
									hint="Séparés par des virgules : lofi,chill"
								/>
								<label class="field">
									<span>Pays</span>
									<select class="input" bind:value={station.directory.country}>
										<option value="">Non précisé</option>
										{#each countries as { code, name } (code)}
											<option value={code}>{name}</option>
										{/each}
									</select>
									{#if errors.country}
										<span class="error" role="alert">{errors.country}</span>
									{/if}
								</label>
								<Field
									label="Langues"
									bind:value={station.directory.languages}
									error={errors.languages}
									hint="Codes séparés par des virgules : fr,en"
								/>
							</div>
						{/if}
					{/snippet}
				</Form>
			</section>

			<section class="card addresses">
				<h2>Image</h2>
				<CoverEditor
					bind:cover={station.cover}
					url={own('/cover')}
					hint="Elle s’affiche pour les fichiers sans pochette et pendant les directs, et sert de logo dans les annuaires. Carrée, de préférence."
				/>
			</section>

			<section class="card">
				<h2>Supprimer la station</h2>
				<p class="muted">
					Son planning, ses clocks, ses playlists, son historique et ses statistiques disparaissent avec elle.
				</p>
				<div class="row">
					<button class="button button--danger" onclick={() => (deleting = true)}>
						Supprimer la station
					</button>
				</div>
			</section>
		{:else if view === 'broadcast'}
			<section class="card">
				<Form submit={saveBroadcast} label="Enregistrer">
					{#snippet children({ errors })}
						{#if station}
							<h2>Antenne</h2>
							<div class="two">
								<Field
									label="Adresse du flux"
									bind:value={station.mount}
									error={errors.mount}
									hint="Elle ne se change que hors antenne : les auditeurs devront prendre la nouvelle."
								/>
								<label class="field">
									<span>En dehors du planning</span>
									<select class="input" bind:value={station.clock_id}>
										<option value={null}>Toute la musique, au hasard</option>
										{#each clocks as { id, name } (id)}<option value={id}>{name}</option>{/each}
									</select>
								</label>
							</div>
							<h2>Rotation</h2>
							<div class="two">
								<Field
									label="Écart entre deux titres du même artiste, en minutes"
									type="number"
									min="0"
									max="1440"
									bind:value={station.artist_gap}
									error={errors.artist_gap}
									hint={lasting(station.artist_gap)}
								/>
								<Field
									label="Écart entre deux passages du même titre, en minutes"
									type="number"
									min="0"
									max="10080"
									bind:value={station.title_gap}
									error={errors.title_gap}
									hint={lasting(station.title_gap)}
								/>
							</div>
							<p class="muted rule">
								Pour la musique jouée au hasard, quelle que soit la playlist. Un fichier sans artiste ne
								compte pas comme un même artiste.
							</p>
							<Shortages list={short} />
							<h2>Son</h2>
							<label class="field narrow">
								<span>
									Fondu entre les morceaux : {station.crossfade
										? `${station.crossfade.toLocaleString('fr-FR')} s`
										: 'aucun'}
								</span>
								<input type="range" min="0" max="15" step="0.5" bind:value={station.crossfade} />
							</label>
							<label class="check narrow">
								<input type="checkbox" bind:checked={station.normalize} />
								<span>Même volume pour tous les morceaux</span>
							</label>
							<h2>Interruptions</h2>
							<BedVolume
								label="Volume du fond sonore"
								bind:value={station.bed_below}
								error={errors.bed_below}
								hint="Pour les nouvelles interruptions. Chacune peut avoir le sien."
							/>
							{#if others.length}
								<label class="check narrow">
									<input type="checkbox" bind:checked={applied} />
									<span>
										Appliquer aussi aux interruptions existantes
										<small class="muted">
											Réglées autrement : {others
												.map(({ name, bed_below }) => `${name} (${bed_below} dB)`)
												.join(', ')}.
										</small>
									</span>
								</label>
							{/if}
						{/if}
					{/snippet}
				</Form>
			</section>

			<StandbySound />

			<section class="card addresses">
				<h2>Adresses</h2>
				<Copy label="Flux à donner aux auditeurs" value={station.stream_url} />
				<Copy
					label="Pochette du titre en cours, pour un site ou une application"
					value="{location.origin}/stations/{station.id}/cover"
				/>
				<Copy label="Dossier de musique sur le serveur" value={station.media} />
			</section>
		{:else if view === 'djs'}
			<section class="card">
				<div class="page-head">
					<div>
						<h2>DJ</h2>
						<p class="muted">
							Ils prennent l’antenne en direct avec un logiciel de diffusion, comme BUTT ou Mixxx.
							{#if station.live}
								Réglages Icecast : port <strong>{station.live.port}</strong>, point de montage
								<strong>{station.live.mount}</strong>, avec leur identifiant et leur mot de passe.
							{:else}
								Le direct n’est pas activé sur ce serveur.
							{/if}
						</p>
					</div>
					<button
						class="button"
						onclick={() => (dj = { id: null, name: '', username: '', password: '', enabled: true })}
					>
						<Plus aria-hidden="true" /> Ajouter un DJ
					</button>
				</div>
				<div class="lines">
					{#each djs as person (person.id)}
						<div>
							<span class="grow">
								{person.name} <span class="muted">{person.username}</span>
								{#if !person.enabled}<span class="tag">Désactivé</span>{/if}
							</span>
							<span class="muted when">
								{person.last_live_at
									? `Dernier direct : ${at(person.last_live_at, live.now?.station.timezone ?? 'UTC', { day: 'numeric', month: 'short' })}`
									: 'Jamais en direct'}
							</span>
							<span class="icons">
								<button
									class="button button--quiet button--danger button--icon"
									onclick={() => (removing = person)}
									aria-label="Supprimer {person.name}"
									title="Supprimer"
								>
									<Trash aria-hidden="true" />
								</button>
								<button
									class="button button--quiet button--icon"
									onclick={() => (dj = { ...person, password: '' })}
									aria-label="Modifier {person.name}"
									title="Modifier"
								>
									<Pencil aria-hidden="true" />
								</button>
							</span>
						</div>
					{/each}
				</div>
			</section>
		{:else if view === 'api'}
			<section class="card addresses">
				<h2>API publique</h2>
				<p class="muted">
					Pour afficher la station sur un site ou dans une application. Ces adresses répondent en JSON, sans
					compte ni clé, jusqu’à 120 requêtes par minute et par visiteur.
				</p>
				<Copy
					label="Titre en cours"
					value="{api}/now"
					hint="Avec sa pochette et l’heure prévue du suivant."
					open
				/>
				<Copy
					label="Derniers titres"
					value="{api}/history"
					hint="Sans jingles ni publicités. Options : ?limit=10 (100 au plus, 20 par défaut), from et to pour une période."
					open
				/>
				<Copy
					label="Planning"
					value="{api}/schedule"
					hint="Les programmes et leurs interruptions, sur 7 jours. Options : ?from=2026-01-05 pour le premier jour, days pour le nombre de jours (7 au plus)."
					open
				/>
				<p class="muted">
					Les noms des clocks et des interruptions sont visibles dans le planning : n’y écris rien de
					confidentiel.
				</p>
			</section>
		{:else if view === 'assistant'}
			<AccessKeys />
		{/if}
		<!-- Always there: the countries being chosen stay when the tab changes. -->
		<div hidden={view !== 'countries'}><GeoBlocking /></div>
		<div class="directory" hidden={view !== 'directory'}><Directory /></div>
	{/if}
</div>

{#if dj}
	<Dialog title={dj.id ? 'Modifier le DJ' : 'Ajouter un DJ'} onclose={() => (dj = null)}>
		<Form submit={saveDj} label="Enregistrer">
			{#snippet children({ errors })}
				{#if dj}
					<Field label="Nom à l’antenne" bind:value={dj.name} error={errors.name} />
					<Field label="Identifiant" bind:value={dj.username} error={errors.username} autocomplete="off" />
					<Field
						label="Mot de passe"
						type="password"
						bind:value={dj.password}
						error={errors.password}
						autocomplete="new-password"
						hint={dj.id
							? 'Laisse vide pour garder l’actuel.'
							: '10 caractères au moins. Il passe en clair sur le réseau : ne réutilise pas un mot de passe important.'}
					/>
					<label class="check">
						<input type="checkbox" bind:checked={dj.enabled} /> Peut prendre l’antenne
					</label>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{:else if removing}
	<Confirm
		title="Supprimer {removing.name} ?"
		label="Supprimer le DJ"
		onconfirm={removeDj}
		onclose={() => (removing = null)}
	>
		<p>Il ne pourra plus prendre l’antenne.</p>
	</Confirm>
{:else if deleting && station}
	<Confirm
		title="Supprimer « {current.station?.name} » ?"
		label="Supprimer la station"
		expected={current.station?.name}
		onconfirm={destroy}
		onclose={() => (deleting = false)}
	>
		<p>
			Elle quitte l’antenne et disparaît avec son planning, ses playlists, son historique et ses statistiques.
			{#if station.owns_media}
				Les fichiers de son dossier de musique sont supprimés aussi.
			{:else}
				Les fichiers de son dossier de musique restent sur le serveur.
			{/if}
			C’est définitif.
		</p>
	</Confirm>
{/if}

<style>
	.addresses {
		display: grid;
		gap: 0.9rem;
	}
	.addresses h2 {
		margin: 0;
	}
	.directory:not([hidden]) {
		display: grid;
		gap: inherit;
	}
	.two {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
		gap: 0.9rem;
	}
	h2:not(:first-child) {
		margin-top: 0.6rem;
	}
	.muted + .row {
		margin-top: 0.8rem;
	}
	.rule {
		margin: 0;
	}
	.when {
		font-size: 0.87rem;
	}
</style>
