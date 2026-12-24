<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Pencil from '@lucide/svelte/icons/pencil';
	import Plus from '@lucide/svelte/icons/plus';
	import Trash from '@lucide/svelte/icons/trash-2';
	import type { Registration, ServerSettings, User } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Confirm from '#lib/components/Confirm.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { session } from '#lib/session.svelte.ts';
	import { reload } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let users = $state<User[]>([]);
	let user = $state<{
		id: number | null;
		name: string;
		email: string;
		password: string;
		is_admin: boolean;
	} | null>(null);
	let removing = $state<User | null>(null);

	let server = $state<ServerSettings>();
	const choices: Record<Registration, [string, string]> = {
		closed: ['Fermées', 'Tu crées les comptes toi-même, ci-dessous.'],
		invitation: ['Sur invitation', 'Une invitation dans une équipe permet de créer un compte.'],
		open: ['Ouvertes', 'Tout le monde peut créer un compte et ouvrir des stations.']
	};

	const loadServer = async () => (server = await get<ServerSettings>('/server'));
	attempt(loadServer);

	const choose = (registration: Registration) =>
		attempt(async () => {
			try {
				await call('PATCH', '/server', { registration });
			} finally {
				await loadServer();
			}
			await reload();
		}, 'Réglage enregistré.');

	const load = async () => (users = await get<User[]>('/users'));
	attempt(load);

	/** An empty password means: keep the current one. */
	async function save() {
		const { id, name, email, password, is_admin } = user!;
		const body = { name, email, is_admin, ...(password || !id ? { password } : {}) };
		await (id ? call('PATCH', `/users/${id}`, body) : call('POST', '/users', body));
		user = null;
		await load();
	}

	const remove = () =>
		attempt(async () => {
			await call('DELETE', `/users/${removing!.id}`);
			removing = null;
			await load();
		}, 'Compte supprimé.');
</script>

<svelte:head><title>Serveur · Fadrcast</title></svelte:head>

<div class="page">
	<h1>Serveur</h1>

	{#if server}
		<section class="card">
			<h2>Inscriptions</h2>
			<div role="radiogroup" aria-label="Inscriptions" class="choices">
				{#each Object.entries(choices) as [value, [name, hint]] (value)}
					<label class="check">
						<input
							type="radio"
							name="registration"
							{value}
							checked={server.registration === value}
							disabled={value === 'open' && !server.mail}
							onchange={() => choose(value as Registration)}
						/>
						<span>
							{name}
							<small class="muted">
								{hint}
								{#if value === 'open' && !server.mail}
									Il faut d’abord régler l’envoi d’e-mails (<code>SMTP_HOST</code>).
								{/if}
							</small>
						</span>
					</label>
				{/each}
			</div>
		</section>
	{/if}

	<section class="card">
		<div class="page-head">
			<div>
				<h2>Comptes</h2>
				<p class="muted">Chaque compte a son équipe, où il crée ses stations.</p>
			</div>
			<button
				class="button"
				onclick={() => (user = { id: null, name: '', email: '', password: '', is_admin: false })}
			>
				<Plus aria-hidden="true" /> Ajouter un compte
			</button>
		</div>
		<div class="lines">
			{#each users as person (person.id)}
				<div>
					<span class="grow">
						{person.name} <span class="muted">{person.email}</span>
						{#if person.is_admin}<span class="tag">Administrateur du serveur</span>{/if}
					</span>
					<span class="icons">
						{#if person.id !== session.user?.id}
							<button
								class="button button--quiet button--danger button--icon"
								onclick={() => (removing = person)}
								aria-label="Supprimer {person.name}"
								title="Supprimer"
							>
								<Trash aria-hidden="true" />
							</button>
						{/if}
						<button
							class="button button--quiet button--icon"
							onclick={() => (user = { ...person, password: '' })}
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
</div>

{#if user}
	<Dialog title={user.id ? 'Modifier le compte' : 'Ajouter un compte'} onclose={() => (user = null)}>
		<Form submit={save} label="Enregistrer">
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
					<label class="check">
						<input type="checkbox" bind:checked={user.is_admin} disabled={user.id === session.user?.id} />
						Administrateur du serveur : gère les comptes
					</label>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{:else if removing}
	<Confirm
		title="Supprimer {removing.name} ?"
		label="Supprimer le compte"
		expected={removing.email}
		onconfirm={remove}
		onclose={() => (removing = null)}
	>
		<p>
			Les équipes où ce compte est seul disparaissent avec lui : leurs stations, leur musique et leurs
			statistiques aussi.
		</p>
	</Confirm>
{/if}

<style>
	.choices {
		display: grid;
		gap: 0.6rem;
	}
</style>
