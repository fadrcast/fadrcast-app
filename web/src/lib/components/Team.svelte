<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import type { InvitationLink, Membership, Person, Role, StationDetails, TeamDetails } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import { ROLE_HINTS, ROLES, session } from '#lib/session.svelte.ts';
	import { reload } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import Confirm from './Confirm.svelte';
	import Copy from './Copy.svelte';
	import Dialog from './Dialog.svelte';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	let { team }: { team: Membership } = $props();
	const path = $derived(`/teams/${team.id}`);
	const manages = $derived(team.role !== 'editor');
	const owns = $derived(team.role === 'owner');
	const roles = $derived((Object.keys(ROLES) as Role[]).filter((role) => owns || role !== 'owner'));
	const timezones = Intl.supportedValuesOf('timeZone');

	let details = $state<TeamDetails>();
	let name = $state<string | null>(null);
	let station = $state<{ name: string; timezone: string } | null>(null);
	let invitation = $state<{ role: Role; email: string; link: string } | null>(null);
	let leaving = $state<Person | null>(null);
	let deleting = $state(false);

	const load = async () => (details = await get<TeamDetails>(path));
	$effect(() => {
		void path;
		attempt(load);
	});

	async function rename() {
		await call('PATCH', path, { name });
		name = null;
		await reload();
	}

	async function open() {
		const created = await call<StationDetails>('POST', `${path}/stations`, station);
		await reload();
		await goto(`/stations/${created.id}`);
	}

	async function invite() {
		const { token } = await call<InvitationLink>('POST', `${path}/invitations`, {
			role: invitation!.role,
			...(invitation!.email && { email: invitation!.email })
		});
		invitation!.link = `${location.origin}/invitation#${token}`;
		await load();
	}

	const withdraw = (id: number) =>
		attempt(async () => {
			await call('DELETE', `${path}/invitations/${id}`);
			await load();
		}, 'Invitation annulée.');

	const change = (person: Person, role: Role) =>
		attempt(async () => {
			try {
				await call('PATCH', `${path}/members/${person.id}`, { role });
			} finally {
				// Their own role may be the one that changed.
				await Promise.all([load(), reload()]);
			}
		});

	const mine = (person: Person) => person.user_id === session.user?.id;

	const remove = () =>
		attempt(async () => {
			const person = leaving!;
			await call('DELETE', mine(person) ? `${path}/membership` : `${path}/members/${person.id}`);
			leaving = null;
			await (mine(person) ? reload() : load());
		});

	const destroy = () =>
		attempt(async () => {
			await call('DELETE', path);
			deleting = false;
			await reload();
		}, 'Équipe supprimée.');

	const day = (time: number) =>
		new Date(time * 1000).toLocaleDateString('fr-FR', { day: 'numeric', month: 'long' });
</script>

<section class="card">
	<div class="page-head">
		<div>
			<h2>{team.name}</h2>
			<p class="muted">{ROLES[team.role]}. {ROLE_HINTS[team.role]}</p>
		</div>
		{#if manages}
			<button class="button button--quiet" onclick={() => (name = team.name)}>Renommer</button>
		{/if}
	</div>

	<h3>Stations</h3>
	{#each team.stations as { id, name } (id)}
		<div class="line">
			<a href="/stations/{id}">{name}</a>
		</div>
	{:else}
		<p class="muted">Aucune station pour l’instant.</p>
	{/each}
	{#if manages}
		<button
			class={['button', !team.stations.length && 'button--primary']}
			onclick={() => (station = { name: '', timezone: Intl.DateTimeFormat().resolvedOptions().timeZone })}
		>
			Nouvelle station
		</button>
	{/if}

	<h3>Membres</h3>
	{#each details?.members ?? [] as person (person.id)}
		<div class="line">
			<span>{person.name} <span class="muted">{person.email}</span></span>
			<span class="actions">
				{#if manages && (owns || person.role !== 'owner')}
					<select
						class="input"
						aria-label="Rôle de {person.name}"
						value={person.role}
						onchange={(event) => change(person, event.currentTarget.value as Role)}
					>
						{#each roles as role (role)}<option value={role}>{ROLES[role]}</option>{/each}
					</select>
				{:else}
					<span class="tag">{ROLES[person.role]}</span>
				{/if}
				{#if mine(person)}
					<button class="button button--quiet" onclick={() => (leaving = person)}>Quitter</button>
				{:else if manages && (owns || person.role !== 'owner')}
					<button class="button button--quiet button--danger" onclick={() => (leaving = person)}>
						Retirer
					</button>
				{/if}
			</span>
		</div>
	{/each}
	{#each details?.invitations ?? [] as { id, role, email, expires_at } (id)}
		<div class="line">
			<span>
				{email ?? 'Invitation par lien'}
				<span class="muted">en attente, jusqu’au {day(expires_at)}</span>
			</span>
			<span class="actions">
				<span class="tag">{ROLES[role]}</span>
				<button class="button button--quiet button--danger" onclick={() => withdraw(id)}>Annuler</button>
			</span>
		</div>
	{/each}
	<div class="row">
		{#if manages}
			<button class="button" onclick={() => (invitation = { role: 'editor', email: '', link: '' })}>
				Inviter quelqu’un
			</button>
		{/if}
		{#if owns}
			<button class="button button--quiet button--danger" onclick={() => (deleting = true)}>
				Supprimer l’équipe
			</button>
		{/if}
	</div>
</section>

{#if name !== null}
	<Dialog title="Renommer l’équipe" onclose={() => (name = null)}>
		<Form submit={rename} label="Enregistrer">
			{#snippet children({ errors })}
				<Field label="Nom" bind:value={name} error={errors.name} />
			{/snippet}
		</Form>
	</Dialog>
{:else if station}
	<Dialog title="Nouvelle station" onclose={() => (station = null)}>
		<Form submit={open} label="Créer la station">
			{#snippet children({ errors })}
				{#if station}
					<Field label="Nom" bind:value={station.name} error={errors.name} />
					<Field
						label="Fuseau horaire"
						list="timezones-{team.id}"
						bind:value={station.timezone}
						error={errors.timezone}
						hint="Le planning suit cette heure."
					/>
					<datalist id="timezones-{team.id}">
						{#each timezones as zone (zone)}<option value={zone}></option>{/each}
					</datalist>
					<p class="muted">Elle a sa propre bibliothèque, son planning, son flux et ses statistiques.</p>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{:else if invitation?.link}
	<Dialog title="Invitation prête" onclose={() => (invitation = null)}>
		{#if invitation.email}
			<p>Le message est parti à {invitation.email}. Tu peux aussi donner le lien toi-même.</p>
		{:else}
			<p>Envoie ce lien à la personne.</p>
		{/if}
		<p class="muted">Il sert une seule fois, pendant 7 jours, et ne sera plus affiché.</p>
		<Copy label="Lien d’invitation" value={invitation.link} />
	</Dialog>
{:else if invitation}
	<Dialog title="Inviter quelqu’un" onclose={() => (invitation = null)}>
		<Form submit={invite} label={invitation.email ? 'Envoyer l’invitation' : 'Créer le lien'}>
			{#snippet children({ errors })}
				{#if invitation}
					<label class="field">
						<span>Rôle</span>
						<select class="input" bind:value={invitation.role}>
							{#each roles as role (role)}<option value={role}>{ROLES[role]}</option>{/each}
						</select>
						<small>{ROLE_HINTS[invitation.role]}</small>
					</label>
					{#if session.mail}
						<Field
							label="Adresse e-mail (facultatif)"
							type="email"
							bind:value={invitation.email}
							error={errors.email}
							autocomplete="off"
							hint="Pour lui envoyer le lien directement."
						/>
					{/if}
					{#if session.registration === 'closed'}
						<p class="muted">
							Ce serveur n’accepte pas de nouveau compte : la personne doit déjà en avoir un.
						</p>
					{/if}
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{:else if leaving}
	<Confirm
		title={mine(leaving) ? `Quitter « ${team.name} » ?` : `Retirer ${leaving.name} ?`}
		label={mine(leaving) ? 'Quitter l’équipe' : 'Retirer de l’équipe'}
		onconfirm={remove}
		onclose={() => (leaving = null)}
	>
		<p>
			{mine(leaving) ? 'Tu n’auras' : 'Cette personne n’aura'} plus accès aux stations de l’équipe. Le compte est
			conservé.
		</p>
	</Confirm>
{:else if deleting}
	<Confirm
		title="Supprimer « {team.name} » ?"
		label="Supprimer l’équipe"
		expected={team.name}
		onconfirm={destroy}
		onclose={() => (deleting = false)}
	>
		<p>
			{#if team.stations.length}
				Ses stations quittent l’antenne et disparaissent avec leur musique, leur planning et leurs
				statistiques : {team.stations.map(({ name }) => name).join(', ')}.
			{/if}
			C’est définitif.
		</p>
	</Confirm>
{/if}

<style>
	h3 {
		margin: 1.1rem 0 0.4rem;
		font-size: 0.95rem;
	}
	.line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
		min-height: 2.6rem;
		padding: 0.35rem 0;
		border-top: 1px solid var(--line);
	}
	.actions {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		margin-left: auto;
	}
	.actions .input {
		width: auto;
	}
	section .row,
	section > .button {
		margin-top: 0.7rem;
	}
</style>
