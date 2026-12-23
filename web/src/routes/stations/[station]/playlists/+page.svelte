<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import type { Playlist, Summary } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import Mode from '#lib/components/Mode.svelte';
	import { count, length } from '#lib/format.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	let playlists = $state<Summary[]>();
	let creating = $state(false);
	let form = $state<Pick<Playlist, 'name' | 'mode'>>({ name: '', mode: 'shuffle' });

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
		<button class="button button--primary" onclick={() => (creating = true)}>Nouvelle playlist</button>
	</header>
	{#if playlists?.length}
		<ul class="list">
			{#each playlists as playlist (playlist.id)}
				<li>
					<a class="card" href={own(`/playlists/${playlist.id}`)}>
						<h2>{playlist.name}</h2>
						<p class="muted">
							{count(playlist.tracks_count, 'morceau', 'morceaux')} · {length(playlist.duration_ms)}
						</p>
						<span class="tag">{playlist.mode === 'shuffle' ? 'Aléatoire' : 'Dans l’ordre'}</span>
						{#if playlist.unplayable_count}
							<span class="tag tag--bad">
								{count(playlist.unplayable_count, 'morceau ignoré', 'morceaux ignorés')}
							</span>
						{/if}
					</a>
				</li>
			{/each}
		</ul>
	{:else if playlists}
		<p class="card empty">
			Aucune playlist. En attendant, toute la bibliothèque passe à l’antenne au hasard.
		</p>
	{/if}
</div>

{#if creating}
	<Dialog title="Nouvelle playlist" onclose={() => (creating = false)}>
		<Form submit={create} label="Créer">
			{#snippet children({ errors })}
				<Field label="Nom" bind:value={form.name} error={errors.name} />
				<Mode bind:value={form.mode} />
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
		display: block;
		height: 100%;
		text-decoration: none;
	}
	a:hover {
		border-color: var(--line-strong);
	}
	p {
		margin: 0.2rem 0 0.7rem;
	}
	.empty {
		margin: 0;
	}
</style>
