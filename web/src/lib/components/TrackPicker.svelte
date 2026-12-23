<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Track } from '#lib/api.ts';
	import { get, type Page } from '#lib/client.ts';
	import { ALL_CATEGORIES, CATEGORIES, named } from '#lib/format.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let {
		label,
		value = $bindable(),
		title,
		optional = false,
		error
	}: {
		label: string;
		value: number | null;
		/** Of the track chosen so far. */
		title: string | null;
		optional?: boolean;
		error?: string;
	} = $props();

	// svelte-ignore state_referenced_locally
	let chosen = $state(title);
	// svelte-ignore state_referenced_locally
	let open = $state(value === null && !optional);
	let search = $state('');
	let found = $state<Track[]>([]);
	const id = $props.id();

	$effect(() => {
		if (!open) return;
		const query = new URLSearchParams({ state: 'playable', per_page: '100', search: search.trim() });
		const timer = setTimeout(
			() => attempt(async () => (found = (await get<Page<Track>>(own(`/tracks?${query}`))).data)),
			search ? 200 : 0
		);
		return () => clearTimeout(timer);
	});
	const groups = $derived(
		ALL_CATEGORIES.map((category) => ({
			name: CATEGORIES[category].name,
			tracks: found.filter((track) => track.category === category)
		})).filter(({ tracks }) => tracks.length)
	);

	function choose(event: Event & { currentTarget: HTMLSelectElement }) {
		const track = found.find((track) => track.id === Number(event.currentTarget.value));
		if (!track) return;
		value = track.id;
		chosen = named(track);
	}
</script>

<div class="field" role="group" aria-labelledby="{id}-label">
	<span id="{id}-label">{label}</span>
	{#if value !== null || !open}
		<div class="row">
			{#if value !== null}<strong>{chosen ?? 'Fichier supprimé'}</strong>{/if}
			<button class="button" type="button" onclick={() => (open = !open)}>
				{open ? 'Fermer' : value === null ? 'Choisir un fichier' : 'Changer'}
			</button>
			{#if optional && value !== null}
				<button class="button button--quiet" type="button" onclick={() => ((value = null), (open = false))}>
					Retirer
				</button>
			{/if}
		</div>
	{/if}
	{#if open}
		<input class="input" type="search" placeholder="Chercher dans la bibliothèque" bind:value={search} />
		<select class="input" size="6" aria-label="Fichiers trouvés" onchange={choose}>
			{#each groups as group (group.name)}
				<optgroup label={group.name}>
					{#each group.tracks as track (track.id)}
						<option value={track.id} selected={track.id === value}>{named(track)}</option>
					{/each}
				</optgroup>
			{:else}
				<option disabled>Aucun fichier trouvé</option>
			{/each}
		</select>
	{/if}
	{#if error}<span class="error">{error}</span>{/if}
</div>

<style>
	strong {
		font-weight: 550;
	}
	select {
		height: auto;
	}
</style>
