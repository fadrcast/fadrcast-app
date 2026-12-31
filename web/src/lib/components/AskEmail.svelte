<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Asks for an address, where a link is sent. -->
<script lang="ts">
	import { call } from '#lib/client.ts';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	let { path, label }: { path: string; label: string } = $props();
	let email = $state('');
	let sent = $state(false);

	async function submit() {
		await call('POST', path, { email });
		sent = true;
	}
</script>

{#if sent}
	<p>
		Si l’adresse <strong>{email}</strong> convient, un message vient de partir. Ouvre le lien qu’il contient dans
		l’heure.
	</p>
	<p class="muted">Rien reçu ? Regarde dans les courriers indésirables.</p>
{:else}
	<Form {submit} {label} icon="send">
		{#snippet children({ errors })}
			<Field
				label="Adresse e-mail"
				type="email"
				bind:value={email}
				error={errors.email}
				autocomplete="username"
			/>
		{/snippet}
	</Form>
{/if}
