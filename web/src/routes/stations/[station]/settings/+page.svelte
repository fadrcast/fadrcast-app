<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import type { Dj, StationDetails, Summary } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Confirm from '#lib/components/Confirm.svelte';
	import Copy from '#lib/components/Copy.svelte';
	import CoverEditor from '#lib/components/CoverEditor.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { at } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { current, own, reload } from '#lib/station.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	const timezones = Intl.supportedValuesOf('timeZone');

	let station = $state<StationDetails>();
	let playlists = $state<Summary[]>([]);
	let djs = $state<Dj[]>([]);
	type NewDj = { id: number | null; name: string; username: string; password: string; enabled: boolean };
	let dj = $state<NewDj | null>(null);
	let removing = $state<Dj | null>(null);
	let deleting = $state(false);

	const loadDjs = async () => (djs = await get<Dj[]>(own('/djs')));
	attempt(async () => {
		if (!current.managed) return;
		[station, playlists] = await Promise.all([
			get<StationDetails>(own('')),
			get<Summary[]>(own('/playlists')),
			loadDjs()
		]);
	});

	async function saveStation() {
		const {
			name,
			mount,
			timezone,
			playlist_id,
			crossfade,
			normalize,
			jingle_playlist_id,
			jingle_every,
			jingle_unit
		} = station!;
		station = await call<StationDetails>('PATCH', own(''), {
			name,
			mount,
			timezone,
			playlist_id,
			crossfade,
			normalize,
			jingle_playlist_id,
			jingle_every,
			jingle_unit
		});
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
							<Field
								label="Adresse du flux"
								bind:value={station.mount}
								error={errors.mount}
								hint="Elle ne se change que hors antenne : les auditeurs devront prendre la nouvelle."
							/>
							<datalist id="timezones">
								{#each timezones as zone (zone)}<option value={zone}></option>{/each}
							</datalist>
							<label class="field">
								<span>En dehors du planning</span>
								<select class="input" bind:value={station.playlist_id}>
									<option value={null}>Toute la bibliothèque, au hasard</option>
									{#each playlists as playlist (playlist.id)}<option value={playlist.id}>
											{playlist.name}
										</option>{/each}
								</select>
							</label>
						</div>
						<h2>Son</h2>
						<label class="field">
							<span>
								Fondu entre les morceaux : {station.crossfade
									? `${station.crossfade.toLocaleString('fr-FR')} s`
									: 'aucun'}
							</span>
							<input type="range" min="0" max="15" step="0.5" bind:value={station.crossfade} />
						</label>
						<label class="check">
							<input type="checkbox" bind:checked={station.normalize} />
							<span>Même volume pour tous les morceaux</span>
						</label>
						<h2>Jingles</h2>
						<div class="two">
							<label class="field">
								<span>Playlist de jingles</span>
								<select class="input" bind:value={station.jingle_playlist_id}>
									<option value={null}>Aucun jingle</option>
									{#each playlists as playlist (playlist.id)}<option value={playlist.id}>
											{playlist.name}
										</option>{/each}
								</select>
							</label>
							{#if station.jingle_playlist_id}
								<div class="field">
									<span id="every">Un jingle tous les</span>
									<div class="every">
										<input
											class="input"
											type="number"
											min="1"
											aria-labelledby="every"
											bind:value={station.jingle_every}
										/>
										<select class="input" aria-label="Unité" bind:value={station.jingle_unit}>
											<option value="tracks">morceaux</option>
											<option value="minutes">minutes</option>
										</select>
									</div>
									{#if errors.jingle_every}<span class="error">{errors.jingle_every}</span>{/if}
								</div>
							{/if}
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
				hint="Elle s’affiche pour les fichiers sans pochette, et pendant les directs."
			/>
		</section>

		<section class="card addresses">
			<h2>Adresses</h2>
			<Copy label="Flux à donner aux auditeurs" value={station.stream_url} />
			<Copy
				label="Pochette du titre en cours, pour un site ou une application"
				value="{location.origin}/stations/{station.id}/cover"
			/>
			<Copy label="Dossier de musique sur le serveur" value={station.media} />
		</section>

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
					Ajouter un DJ
				</button>
			</div>
			{#each djs as person (person.id)}
				<div class="person">
					<span>
						{person.name} <span class="muted">{person.username}</span>
						{#if !person.enabled}<span class="tag">Désactivé</span>{/if}
					</span>
					<span class="muted when">
						{person.last_live_at
							? `Dernier direct : ${at(person.last_live_at, live.now?.station.timezone ?? 'UTC', { day: 'numeric', month: 'short' })}`
							: 'Jamais en direct'}
					</span>
					<button class="button button--quiet" onclick={() => (dj = { ...person, password: '' })}>
						Modifier
					</button>
					<button class="button button--quiet button--danger" onclick={() => (removing = person)}>
						Supprimer
					</button>
				</div>
			{/each}
		</section>

		<section class="card">
			<h2>Supprimer la station</h2>
			<p class="muted">
				Son planning, ses playlists, son historique et ses statistiques disparaissent avec elle.
			</p>
			<div class="row">
				<button class="button button--quiet button--danger" onclick={() => (deleting = true)}>
					Supprimer la station
				</button>
			</div>
		</section>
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
	.two {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
		gap: 0.9rem;
	}
	.every {
		display: grid;
		grid-template-columns: 5rem 1fr;
		gap: 0.5rem;
	}
	input[type='range'] {
		accent-color: var(--accent);
	}
	.person {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
		padding: 0.45rem 0;
		border-top: 1px solid var(--line);
	}
	.page-head {
		margin-bottom: 0.8rem;
	}
	.when {
		margin-left: auto;
		font-size: 0.87rem;
	}
</style>
