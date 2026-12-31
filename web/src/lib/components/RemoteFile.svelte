<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { RemoteLine } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { RHYTHMS } from '#lib/remote.ts';
	import { own } from '#lib/station.svelte.ts';
	import Dialog from './Dialog.svelte';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	let { onclose, onsaved }: { onclose: () => void; onsaved: () => void } = $props();
	let form = $state({ url: '', title: '', every: null as number | null, starts_on: '', ends_on: '' });

	async function save() {
		const { url, title, every, starts_on, ends_on } = form;
		await call<RemoteLine>('POST', own('/remote-files'), {
			url,
			title: title || null,
			every,
			starts_on: starts_on || null,
			ends_on: ends_on || null
		});
		onsaved();
	}
</script>

<Dialog title="Chronique depuis une adresse" {onclose}>
	<Form submit={save} label="Ajouter" icon="add">
		{#snippet children({ errors })}
			<Field
				label="Adresse du fichier"
				type="url"
				inputmode="url"
				placeholder="https://…/chronique.mp3"
				hint="Le fichier est copié dans la bibliothèque : l’antenne ne dépend pas de l’autre site."
				bind:value={form.url}
				error={errors.url}
			/>
			<Field label="Titre" placeholder="Celui du fichier" bind:value={form.title} error={errors.title} />
			<label class="field">
				<span>Vérifier si le fichier a changé</span>
				<select class="input" bind:value={form.every}>
					{#each RHYTHMS as { every, name } (every)}<option value={every}>{name}</option>{/each}
				</select>
				<small>
					{#if form.every === null}
						À changer pour une adresse dont le contenu est remplacé, comme une chronique du jour.
					{:else}
						Vérifié aussi 5 minutes avant une interruption qui le diffuse. L’ancienne version reste si la
						nouvelle est illisible.
					{/if}
				</small>
			</label>
			<div class="two">
				<Field label="À partir du" type="date" bind:value={form.starts_on} />
				<Field label="Jusqu’au" type="date" bind:value={form.ends_on} error={errors.ends_on} />
			</div>
		{/snippet}
	</Form>
</Dialog>

<style>
	.two {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(10.5rem, 100%), 1fr));
		align-items: start;
		gap: 0.8rem;
	}
</style>
