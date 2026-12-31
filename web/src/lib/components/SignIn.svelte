<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Session } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { signedIn } from '#lib/session.svelte.ts';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	let form = $state({ email: '', password: '', remember: true });
	const submit = async () => signedIn(await call<Session>('POST', '/session', form));
</script>

<Form {submit} label="Se connecter" icon="login">
	{#snippet children({ errors })}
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
			autocomplete="current-password"
		/>
		<label class="check"><input type="checkbox" bind:checked={form.remember} /> Rester connecté</label>
	{/snippet}
</Form>
