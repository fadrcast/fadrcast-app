<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import { goto } from '$app/navigation';
	import type { Playlist, Summary } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { ALL_CATEGORIES, CATEGORIES, count, length } from '#lib/format.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	let playlists = $state<Summary[]>();
	let creating = $state(false);
	let form = $state<Pick<Playlist, 'name' | 'category'>>({
		name: '',
		category: 'music'
	});

	attempt(async () => (playlists = await get<Summary[]>(own('/playlists'))));

	async function create() {
		const playlist = await call<Playlist>('POST', own('/playlists'), form);
		await goto(own(`/playlists/${playlist.id}`));
	}
</script>

<svelte:head><title>Playlists · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<h1>Playlists</h1>
		<button class="button button--primary" onclick={() => (creating = true)}>
			<Plus aria-hidden="true" /> Nouvelle playlist
		</button>
	</header>
	{#if playlists?.length}
		<ul class="list">
			{#each playlists as playlist (playlist.id)}
				<li>
					<a class="card" href={own(`/playlists/${playlist.id}`)}>
						<h2>{playlist.name}</h2>
						<p class="muted">
							{count(playlist.tracks_count, 'fichier')} · {length(playlist.duration_ms)}
						</p>
						{#if playlist.category !== 'music'}
							<span class="tag">{CATEGORIES[playlist.category].name}</span>
						{/if}
						{#if playlist.unplayable_count}
							<span class="tag tag--bad">
								{count(playlist.unplayable_count, 'fichier ignoré', 'fichiers ignorés')}
							</span>
						{/if}
					</a>
				</li>
			{/each}
		</ul>
	{:else if playlists}
		<p class="card empty">Aucune playlist. Crées-en une, puis ajoute-la à une clock pour la diffuser.</p>
	{/if}
</div>

{#if creating}
	<Dialog title="Nouvelle playlist" onclose={() => (creating = false)}>
		<Form submit={create} label="Créer">
			{#snippet children({ errors })}
				<Field label="Nom" bind:value={form.name} error={errors.name} />
				<label class="field">
					<span>Contenu</span>
					<select class="input" bind:value={form.category}>
						<!-- The station chooses the fillers by itself. -->
						{#each ALL_CATEGORIES.filter((name) => name !== 'filler') as name (name)}
							<option value={name}>{CATEGORIES[name].name}</option>
						{/each}
					</select>
					<small>Une playlist ne contient que des fichiers de cette catégorie.</small>
				</label>
			{/snippet}
		</Form>
	</Dialog>
{/if}

<style>
	.list {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
		gap: 0.9rem;
	}
	a {
		display: grid;
		grid-template-rows: auto auto 1fr;
		justify-items: start;
		height: 100%;
		text-decoration: none;
	}
	a:hover h2 {
		text-decoration: underline;
		text-underline-offset: 0.2em;
	}
	a:hover {
		border-color: var(--line-strong);
	}
	h2 {
		margin: 0;
	}
	.tag {
		margin-top: 0.6rem;
	}
</style>
