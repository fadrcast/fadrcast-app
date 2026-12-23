<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Dj, Role, Station, Summary, User } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { at } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { session } from '#lib/session.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	const admin = session.user?.role === 'admin';
	const roles: Record<Role, string> = { admin: 'Administrateur', editor: 'Programmateur' };
	const timezones = Intl.supportedValuesOf('timeZone');

	let station = $state<Station>();
	let playlists = $state<Summary[]>([]);
	let djs = $state<Dj[]>([]);
	let users = $state<User[]>([]);
	let password = $state({ current_password: '', password: '' });
	type Person = { id: number | null; name: string; password: string };
	let dj = $state<(Person & { username: string; enabled: boolean }) | null>(null);
	let user = $state<(Person & { email: string; role: Role }) | null>(null);
	let removing = $state<{ path: string; name: string } | null>(null);

	const loadPeople = async () => {
		[djs, users] = await Promise.all([get<Dj[]>('/djs'), get<User[]>('/users')]);
	};
	attempt(async () => {
		[station, playlists] = await Promise.all([get<Station>('/station'), get<Summary[]>('/playlists')]);
		if (admin) await loadPeople();
	});

	async function saveStation() {
		const {
			name,
			timezone,
			playlist_id,
			crossfade,
			normalize,
			jingle_playlist_id,
			jingle_every,
			jingle_unit
		} = station!;
		station = await call<Station>('PATCH', '/station', {
			name,
			timezone,
			playlist_id,
			crossfade,
			normalize,
			jingle_playlist_id,
			jingle_every,
			jingle_unit
		});
		toast('Réglages enregistrés. Ils s’appliquent au prochain morceau.');
	}

	async function savePassword() {
		await call('PUT', '/password', password);
		password = { current_password: '', password: '' };
		toast('Mot de passe modifié.');
	}

	/** An empty password means: keep the current one. */
	async function savePerson(kind: 'djs' | 'users', person: Person) {
		const { id, password, ...rest } = person;
		const body = password || !id ? { ...rest, password } : rest;
		await (id ? call('PATCH', `/${kind}/${id}`, body) : call('POST', `/${kind}`, body));
		dj = user = null;
		await loadPeople();
	}

	async function remove() {
		if (await attempt(() => call('DELETE', removing!.path), 'Compte supprimé.')) {
			removing = null;
			await loadPeople();
		}
	}

	const logout = () =>
		attempt(async () => {
			await call('DELETE', '/session');
			session.user = null;
		});
</script>

<svelte:head><title>Réglages · Fadrcast</title></svelte:head>

<div class="page">
	<h1>Réglages</h1>

	{#if admin && station}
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

		<section class="card">
			<div class="page-head">
				<div>
					<h2>DJ</h2>
					<p class="muted">
						Ils prennent l’antenne en direct avec un logiciel de diffusion, comme BUTT ou Mixxx.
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
					<button
						class="button button--quiet button--danger"
						onclick={() => (removing = { path: `/djs/${person.id}`, name: person.name })}
					>
						Supprimer
					</button>
				</div>
			{/each}
		</section>

		<section class="card">
			<div class="page-head">
				<div>
					<h2>Utilisateurs</h2>
					<p class="muted">Un programmateur gère la bibliothèque, les playlists et le planning.</p>
				</div>
				<button
					class="button"
					onclick={() => (user = { id: null, name: '', email: '', password: '', role: 'editor' })}
				>
					Ajouter un utilisateur
				</button>
			</div>
			{#each users as person (person.id)}
				<div class="person">
					<span>{person.name} <span class="muted">{person.email}</span></span>
					<span class="tag when">{roles[person.role]}</span>
					<button class="button button--quiet" onclick={() => (user = { ...person, password: '' })}>
						Modifier
					</button>
					{#if person.id !== session.user?.id}
						<button
							class="button button--quiet button--danger"
							onclick={() => (removing = { path: `/users/${person.id}`, name: person.name })}
						>
							Supprimer
						</button>
					{/if}
				</div>
			{/each}
		</section>
	{/if}

	<section class="card">
		<Form submit={savePassword} label="Changer le mot de passe">
			{#snippet children({ errors })}
				<h2>Mon mot de passe</h2>
				<div class="two">
					<Field
						label="Mot de passe actuel"
						type="password"
						autocomplete="current-password"
						bind:value={password.current_password}
						error={errors.current_password}
					/>
					<Field
						label="Nouveau mot de passe"
						type="password"
						autocomplete="new-password"
						bind:value={password.password}
						error={errors.password}
						hint="10 caractères au moins."
					/>
				</div>
			{/snippet}
			{#snippet extra()}
				<button class="button button--quiet" type="button" onclick={logout}>Se déconnecter</button>
			{/snippet}
		</Form>
	</section>

	<p class="muted about">
		Fadrcast est un logiciel libre, sous licence AGPL-3.0 :
		<a href="https://github.com/fadrcast/fadrcast">code source</a>,
		<a href="/licenses.txt" rel="external">licences des logiciels utilisés</a>.
	</p>
</div>

{#if dj}
	<Dialog title={dj.id ? 'Modifier le DJ' : 'Ajouter un DJ'} onclose={() => (dj = null)}>
		<Form submit={() => savePerson('djs', dj!)} label="Enregistrer">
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
{:else if user}
	<Dialog title={user.id ? 'Modifier l’utilisateur' : 'Ajouter un utilisateur'} onclose={() => (user = null)}>
		<Form submit={() => savePerson('users', user!)} label="Enregistrer">
			{#snippet children({ errors })}
				{#if user}
					<Field label="Nom" bind:value={user.name} error={errors.name} />
					<Field
						label="Adresse e-mail"
						type="email"
						bind:value={user.email}
						error={errors.email}
						autocomplete="off"
					/>
					<Field
						label="Mot de passe"
						type="password"
						bind:value={user.password}
						error={errors.password}
						autocomplete="new-password"
						hint={user.id ? 'Laisse vide pour garder l’actuel.' : '10 caractères au moins.'}
					/>
					<label class="field">
						<span>Rôle</span>
						<select class="input" bind:value={user.role}>
							{#each Object.entries(roles) as [role, label] (role)}<option value={role}>
									{label}
								</option>{/each}
						</select>
					</label>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{:else if removing}
	<Dialog title="Supprimer {removing.name} ?" onclose={() => (removing = null)}>
		<p>Ce compte ne pourra plus se connecter.</p>
		<div class="row end">
			<button class="button" onclick={() => (removing = null)}>Annuler</button>
			<button class="button button--primary" onclick={remove}>Supprimer le compte</button>
		</div>
	</Dialog>
{/if}

<style>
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
	.about {
		font-size: 0.87rem;
	}
	.end {
		justify-content: flex-end;
		margin-top: 1.2rem;
	}
</style>
