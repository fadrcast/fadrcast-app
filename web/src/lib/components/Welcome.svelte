<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Session } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { session, signedIn } from '#lib/session.svelte.ts';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	let form = $state({ code: '', name: '', email: '', password: '', remember: true });
	const submit = async () =>
		signedIn(await call<Session>('POST', session.setup ? '/setup' : '/session', form));
</script>

<svelte:head><title>Connexion · Fadrcast</title></svelte:head>

<main>
	<div class="card">
		<img src="/favicon.svg" alt="" width="44" height="44" />
		<h1>{session.setup ? 'Bienvenue dans Fadrcast' : 'Connexion'}</h1>
		{#if session.setup}
			<p class="muted">Crée le compte administrateur. Le code se trouve dans le journal du serveur.</p>
		{/if}
		<Form {submit} label={session.setup ? 'Créer le compte' : 'Se connecter'}>
			{#snippet children({ errors })}
				{#if session.setup}
					<Field label="Code du serveur" bind:value={form.code} error={errors.code} autocomplete="off" />
					<Field label="Nom" bind:value={form.name} error={errors.name} autocomplete="name" />
				{/if}
				<Field
					label="Adresse e-mail"
					type="email"
					bind:value={form.email}
					error={errors.email}
					autocomplete="username"
				/>
				<Field
					label="Mot de passe"
					type="password"
					bind:value={form.password}
					error={errors.password}
					hint={session.setup ? '10 caractères au moins.' : undefined}
					autocomplete={session.setup ? 'new-password' : 'current-password'}
				/>
				{#if !session.setup}
					<label class="check"><input type="checkbox" bind:checked={form.remember} /> Rester connecté</label>
				{/if}
			{/snippet}
		</Form>
	</div>
</main>

<style>
	main {
		display: grid;
		place-items: center;
		min-height: 100dvh;
		padding: 1rem;
	}
	.card {
		display: grid;
		gap: 0.9rem;
		width: min(25rem, 100%);
		padding: 1.8rem;
	}
</style>
