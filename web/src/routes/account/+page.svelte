<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { call } from '#lib/client.ts';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { logout, session } from '#lib/session.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';

	let password = $state({ current_password: '', password: '' });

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
		<button class="button" onclick={logout}>Se déconnecter</button>
	</div>

	<section class="card">
		<Form submit={savePassword} label="Changer le mot de passe">
			{#snippet children({ errors })}
				<h2>Mot de passe</h2>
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
	</section>

	<p class="muted about">
		Fadrcast est un logiciel libre, sous licence AGPL-3.0 :
		<a href="https://github.com/fadrcast/fadrcast">code source</a>,
		<a href="/licenses.txt" rel="external">licences des logiciels utilisés</a>.
	</p>
</div>

<style>
	.about {
		font-size: 0.87rem;
	}
</style>
