<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { User } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Confirm from '#lib/components/Confirm.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { session } from '#lib/session.svelte.ts';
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
				Ajouter un compte
			</button>
		</div>
		{#each users as person (person.id)}
			<div class="person">
				<span>{person.name} <span class="muted">{person.email}</span></span>
				{#if person.is_admin}<span class="tag">Administrateur du serveur</span>{/if}
				<span class="actions">
					<button class="button button--quiet" onclick={() => (user = { ...person, password: '' })}>
						Modifier
					</button>
					{#if person.id !== session.user?.id}
						<button class="button button--quiet button--danger" onclick={() => (removing = person)}>
							Supprimer
						</button>
					{/if}
				</span>
			</div>
		{/each}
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
	.person {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
		padding: 0.45rem 0;
		border-top: 1px solid var(--line);
	}
	.actions {
		margin-left: auto;
	}
	.page-head {
		margin-bottom: 0.8rem;
	}
</style>
