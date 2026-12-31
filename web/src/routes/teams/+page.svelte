<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { call } from '#lib/client.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import Team from '#lib/components/Team.svelte';
	import { session } from '#lib/session.svelte.ts';
	import { reload } from '#lib/station.svelte.ts';

	let name = $state<string | null>(null);

	async function create() {
		await call('POST', '/teams', { name });
		name = null;
		await reload();
	}
</script>

<svelte:head><title>Équipes · Fadrcast</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Équipes et stations</h1>
			<p class="muted">Les membres d’une équipe gèrent ensemble ses stations.</p>
		</div>
		<button class="button" onclick={() => (name = '')}><Icon name="add" /> Nouvelle équipe</button>
	</div>
	{#each session.teams as team (team.id)}
		<Team {team} />
	{:else}
		<div class="empty">
			<p>Tu ne fais partie d’aucune équipe. Crée la tienne pour ouvrir une station.</p>
		</div>
	{/each}
</div>

{#if name !== null}
	<Dialog title="Nouvelle équipe" onclose={() => (name = null)}>
		<Form submit={create} label="Créer l’équipe" icon="group_add">
			{#snippet children({ errors })}
				<Field label="Nom" bind:value={name} error={errors.name} />
			{/snippet}
		</Form>
	</Dialog>
{/if}
