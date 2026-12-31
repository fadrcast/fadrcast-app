<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { call } from '#lib/client.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { logout, session } from '#lib/session.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';

	let password = $state({ current_password: '', password: '' });

	let leaving = $state<{ current_password: string } | null>(null);
	const alone = $derived(session.teams.flatMap((team) => team.stations.map(({ name }) => name)));

	async function destroy() {
		await call('DELETE', '/account', leaving);
		location.assign('/');
	}

	async function savePassword() {
		await call('PUT', '/password', password);
		password = { current_password: '', password: '' };
		toast('Mot de passe modifié.');
	}
</script>

<svelte:head><title>Mon compte · Fadrcast</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Mon compte</h1>
			<p class="muted">{session.user?.name}, {session.user?.email}</p>
		</div>
		<button class="button" onclick={logout}><Icon name="logout" /> Se déconnecter</button>
	</div>

	<section class="card">
		<h2>Mot de passe</h2>
		<div class="narrow">
			<Form submit={savePassword} label="Changer le mot de passe" icon="key">
				{#snippet children({ errors })}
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
				{/snippet}
			</Form>
		</div>
	</section>

	<section class="card">
		<h2>Supprimer mon compte</h2>
		<p class="muted">
			Les équipes où tu es seul disparaissent avec lui, avec leurs stations. Dans les autres, il faut qu’il
			reste un propriétaire.
		</p>
		<div class="row">
			<button class="button button--danger" onclick={() => (leaving = { current_password: '' })}>
				<Icon name="delete" /> Supprimer mon compte
			</button>
		</div>
	</section>

	<p class="muted about">
		Fadrcast est un logiciel libre, sous licence AGPL-3.0 :
		<a href="https://github.com/fadrcast/fadrcast-app">code source</a>,
		<a href="/licenses.txt" rel="external">licences des logiciels utilisés</a>.
	</p>
</div>

{#if leaving}
	<Dialog title="Supprimer mon compte ?" onclose={() => (leaving = null)}>
		<Form submit={destroy} label="Supprimer définitivement" danger>
			{#snippet children({ errors })}
				{#if leaving}
					<p>
						C’est définitif.
						{#if alone.length}
							Si tu es seul dans leur équipe, ces stations disparaissent avec leur musique et leurs
							statistiques : {alone.join(', ')}.
						{/if}
					</p>
					<Field
						label="Mot de passe"
						type="password"
						autocomplete="current-password"
						bind:value={leaving.current_password}
						error={errors.current_password}
					/>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{/if}

<style>
	.muted + .row {
		margin-top: 0.8rem;
	}
	.about {
		font-size: 0.87rem;
	}
</style>
