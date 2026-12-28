<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { DirectoryDetails } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Copy from '#lib/components/Copy.svelte';
	import Form from '#lib/components/Form.svelte';
	import { own } from '#lib/station.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	let directory = $state<DirectoryDetails>();
	attempt(async () => (directory = await get<DirectoryDetails>(own('/directory'))));

	async function save() {
		const { listing } = directory!;
		directory = await call<DirectoryDetails>('PUT', own('/directory'), { listing });
		toast('Réglage enregistré. Le flux l’annoncera à la prochaine mise à l’antenne.');
	}
</script>

{#if directory}
	<section class="card">
		<Form submit={save} label="Enregistrer">
			{#snippet children()}
				{#if directory}
					<h2>Annuaires</h2>
					<p class="muted">
						<a href="https://www.radio-browser.info" target="_blank" rel="noopener">radio-browser.info</a>
						est un annuaire libre de webradios, repris par de nombreuses applications. Le flux peut lui décrire
						la station lui-même.
					</p>
					<fieldset>
						<legend>Ce que le flux annonce</legend>
						<label class="check">
							<input type="radio" bind:group={directory.listing} value="off" />
							<span>Rien de plus que le nom de la station</span>
						</label>
						<label class="check">
							<input type="radio" bind:group={directory.listing} value="listed" />
							<span>La description de la station</span>
						</label>
						<label class="check">
							<input type="radio" bind:group={directory.listing} value="hidden" />
							<span>Une demande de ne pas être référencée</span>
						</label>
					</fieldset>

					{#if directory.listing === 'listed'}
						<p class="muted note">
							La description vient de l’onglet <a href="?view=station" data-sveltekit-reset="false">
								Station
							</a> : site web, genres, pays, langues et image.
						</p>
					{/if}

					{#if directory.listing !== 'off'}
						<p class="muted note">
							Pris en compte à la prochaine mise à l’antenne : arrête puis relance la station.
							radio-browser.info relit ensuite le flux, en un à deux jours.
						</p>
					{/if}
				{/if}
			{/snippet}
		</Form>
	</section>

	{#if directory.listing === 'listed'}
		<section class="card">
			{#if directory.public_url}
				<Copy
					label="Adresse à ajouter sur radio-browser.info"
					value={directory.public_url}
					hint="À ajouter une fois, sur leur site. Elle doit être accessible à tous."
				/>
			{:else}
				<p class="muted">
					Le serveur ne connaît pas l’adresse publique du flux (STREAM_URL) : un annuaire ne pourrait pas
					l’écouter.
				</p>
			{/if}
		</section>
	{/if}
{/if}

<style>
	fieldset {
		display: grid;
		gap: 0.4rem;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 0.3rem;
		padding: 0;
		font-weight: 550;
		font-size: 0.9rem;
	}
	.note {
		font-size: 0.87rem;
	}
</style>
