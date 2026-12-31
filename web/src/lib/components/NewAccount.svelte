<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Session } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { signedIn } from '#lib/session.svelte.ts';
	import { untrack } from 'svelte';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	/** `code`: the first account of the server, that only its owner may create. */
	let {
		path,
		code = false,
		email = '',
		checked = false,
		oncreated
	}: {
		path: string;
		code?: boolean;
		email?: string;
		/** The address comes from an e-mail that they received: it is not theirs to change here. */
		checked?: boolean;
		oncreated?: () => void;
	} = $props();
	let form = $state({ code: '', name: '', email: untrack(() => email), password: '' });
	async function submit() {
		const answer = await call<Session>('POST', path, form);
		oncreated?.();
		signedIn(answer);
	}
</script>

<Form {submit} label="Créer le compte" icon="person_add">
	{#snippet children({ errors })}
		{#if code}
			<Field label="Code du serveur" bind:value={form.code} error={errors.code} autocomplete="off" />
		{/if}
		<Field label="Nom" bind:value={form.name} error={errors.name} autocomplete="name" />
		<Field
			label="Adresse e-mail"
			type="email"
			bind:value={form.email}
			error={errors.email}
			autocomplete="username"
			readonly={checked}
		/>
		<Field
			label="Mot de passe"
			type="password"
			bind:value={form.password}
			error={errors.password}
			hint="10 caractères au moins."
			autocomplete="new-password"
		/>
	{/snippet}
</Form>
