<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ArrowDown from '@lucide/svelte/icons/arrow-down';
	import ArrowUp from '@lucide/svelte/icons/arrow-up';
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import GripVertical from '@lucide/svelte/icons/grip-vertical';
	import Plus from '@lucide/svelte/icons/plus';
	import Search from '@lucide/svelte/icons/search';
	import X from '@lucide/svelte/icons/x';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { ClockDetails, Details, InterruptionDetails, Track } from '#lib/api.ts';
	import { call, get, type Page } from '#lib/client.ts';
	import Cover from '#lib/components/Cover.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { CATEGORIES, clock, count, length, named, playable } from '#lib/format.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	const url = $derived(own(`/playlists/${page.params.id}`));
	let playlist = $state<Details>();
	let dialog = $state<'rename' | 'delete' | null>(null);
	let name = $state('');
	let search = $state('');
	let found = $state<Page<Track>>();
	let dragged = $state<number | null>(null);
	/** The clocks that play it. */
	let users = $state<ClockDetails[]>([]);
	let pages = $state<InterruptionDetails[]>([]);

	const load = async () => (playlist = await get<Details>(url));
	$effect(() => {
		void url;
		attempt(load);
	});

	const tracks = $derived(playlist?.tracks ?? []);
	const total = $derived(tracks.filter(playable).reduce((sum, track) => sum + track.duration_ms, 0));

	// Offer the tracks that are not in the playlist yet.
	const size = $derived(tracks.length);
	$effect(() => {
		void size;
		if (!playlist) return;
		const query = new URLSearchParams({
			category: playlist.category,
			outside: String(playlist.id),
			state: 'playable',
			per_page: '20'
		});
		if (search.trim()) query.set('search', search.trim());
		const timer = setTimeout(
			() => attempt(async () => (found = await get<Page<Track>>(own(`/tracks?${query}`)))),
			200
		);
		return () => clearTimeout(timer);
	});

	/** Show the new order at once, and come back to the truth if the server refuses it. */
	async function write(list: Track[]) {
		if (!playlist) return;
		playlist.tracks = list;
		const saved = await attempt(() => call('PUT', `${url}/tracks`, { track_ids: list.map(({ id }) => id) }));
		if (!saved) await attempt(load);
	}

	function move(from: number, to: number) {
		if (to < 0 || to >= tracks.length || from === to) return;
		const list = [...tracks];
		list.splice(to, 0, ...list.splice(from, 1));
		return write(list);
	}

	const add = (ids: number[]) =>
		attempt(async () => (playlist = await call<Details>('POST', `${url}/tracks`, { track_ids: ids })));

	const askRemoval = () =>
		attempt(async () => {
			const [clocks, interruptions] = await Promise.all([
				get<ClockDetails[]>(own('/clocks')),
				get<InterruptionDetails[]>(own('/interruptions'))
			]);
			pages = interruptions.filter(({ playlist_id }) => playlist_id === playlist!.id);
			users = clocks.filter(({ steps }) => steps.some((step) => step.playlist_id === playlist!.id));
			dialog = 'delete';
		});

	async function rename() {
		await call('PATCH', url, { name });
		dialog = null;
		await load();
	}

	const remove = () =>
		attempt(async () => {
			await call('DELETE', url);
			await goto(own('/playlists'));
		}, 'Playlist supprimée.');
</script>

<svelte:head><title>{playlist?.name ?? 'Playlist'} · Fadrcast</title></svelte:head>

{#if playlist}
	<div class="page">
		<header class="page-head">
			<div>
				<a class="back" href={own('/playlists')}><ChevronLeft aria-hidden="true" />Playlists</a>
				<h1>{playlist.name}</h1>
				{#if playlist.category !== 'music'}<span class="tag">{CATEGORIES[playlist.category].name}</span>{/if}
			</div>
			<div class="row">
				<button
					class="button"
					onclick={() => {
						name = playlist!.name;
						dialog = 'rename';
					}}
				>
					Renommer
				</button>
				<button class="button button--danger" onclick={askRemoval}>Supprimer</button>
			</div>
		</header>

		<div class="columns">
			<section class="card">
				<h2>{count(tracks.length, 'fichier')} · {length(total)}</h2>
				{#if tracks.length}
					<ol>
						{#each tracks as track, index (track.id)}
							<li
								class={{ dragged: dragged === index, gone: !playable(track) }}
								draggable="true"
								ondragstart={(event) => {
									dragged = index;
									event.dataTransfer!.effectAllowed = 'move';
								}}
								ondragend={() => (dragged = null)}
								ondragover={(event) => {
									if (dragged !== null) event.preventDefault();
								}}
								ondrop={(event) => {
									event.preventDefault();
									if (dragged !== null) move(dragged, index);
									dragged = null;
								}}
							>
								<span class="handle" aria-hidden="true"><GripVertical /></span>
								<Cover cover={track.cover} />
								<span class="title">
									{named(track)}
									{#if !playable(track)}<span class="tag tag--bad">
											Ignoré : fichier {track.missing ? 'absent' : 'illisible'}
										</span>{/if}
								</span>
								<span class="muted time">{clock(track.duration_ms / 1000)}</span>
								<span class="icons">
									<button
										class="button button--quiet button--icon"
										disabled={index === 0}
										onclick={() => move(index, index - 1)}
										aria-label="Monter {track.title}"
										title="Monter"
									>
										<ArrowUp aria-hidden="true" />
									</button>
									<button
										class="button button--quiet button--icon"
										disabled={index === tracks.length - 1}
										onclick={() => move(index, index + 1)}
										aria-label="Descendre {track.title}"
										title="Descendre"
									>
										<ArrowDown aria-hidden="true" />
									</button>
									<button
										class="button button--quiet button--icon"
										onclick={() => write(tracks.filter(({ id }) => id !== track.id))}
										aria-label="Retirer {track.title}"
										title="Retirer"
									>
										<X aria-hidden="true" />
									</button>
								</span>
							</li>
						{/each}
					</ol>
				{:else}
					<p class="empty">Playlist vide. Tant qu’elle l’est, les clocks passent à l’étape suivante.</p>
				{/if}
			</section>

			<section class="card">
				<h2>Ajouter</h2>
				<div class="search">
					<Search aria-hidden="true" />
					<input
						class="input"
						type="search"
						placeholder="Chercher dans la bibliothèque"
						aria-label="Chercher dans la bibliothèque"
						bind:value={search}
					/>
				</div>
				{#if found?.data.length}
					<ul>
						{#each found.data as track (track.id)}
							<li>
								<Cover cover={track.cover} />
								<span class="title">{named(track)}</span>
								<span class="muted time">{clock(track.duration_ms / 1000)}</span>
								<span class="icons">
									<button
										class="button button--quiet button--icon"
										onclick={() => add([track.id])}
										aria-label="Ajouter {track.title}"
										title="Ajouter"
									>
										<Plus aria-hidden="true" />
									</button>
								</span>
							</li>
						{/each}
					</ul>
					<div class="row more">
						<button class="button" onclick={() => add(found!.data.map(({ id }) => id))}>
							Ajouter ces {found.data.length}
						</button>
						{#if found.total > found.data.length}
							<span class="muted">sur {found.total} hors de la playlist</span>
						{/if}
					</div>
				{:else if found}
					<p class="empty">
						{search ? 'Aucun fichier ne correspond.' : 'Tous les fichiers de cette catégorie sont déjà ici.'}
					</p>
				{/if}
			</section>
		</div>
	</div>
{/if}

{#if dialog === 'rename'}
	<Dialog title="Renommer la playlist" onclose={() => (dialog = null)}>
		<Form submit={rename} label="Renommer">
			{#snippet children({ errors })}
				<Field label="Nom" bind:value={name} error={errors.name} />
			{/snippet}
		</Form>
	</Dialog>
{:else if dialog === 'delete'}
	<Dialog title="Supprimer « {playlist?.name} » ?" onclose={() => (dialog = null)}>
		{#if users.length}
			<p>
				Elle disparaît aussi de {users.length > 1 ? 'ces clocks' : 'cette clock'} : {users
					.map(({ name }) => `« ${name} »`)
					.join(', ')}.
			</p>
		{/if}
		{#if pages.length}
			<p>
				Plus rien à diffuser pour {pages.length > 1 ? 'ces interruptions' : 'cette interruption'} : {pages
					.map(({ name }) => `« ${name} »`)
					.join(', ')}.
			</p>
		{/if}
		<p>Les fichiers restent dans la bibliothèque.</p>
		<div class="row end">
			<button class="button" onclick={() => (dialog = null)}>Annuler</button>
			<button class="button button--destroy" onclick={remove}>Supprimer la playlist</button>
		</div>
	</Dialog>
{/if}

<style>
	.columns {
		display: grid;
		grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
		align-items: start;
		gap: var(--gap);
	}
	.search {
		margin-bottom: 0.7rem;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-height: 3rem;
		border-top: 1px solid var(--line);
	}
	ol li {
		cursor: grab;
	}
	.dragged {
		opacity: 0.4;
	}
	.gone .title {
		color: var(--ink-3);
	}
	.handle {
		display: grid;
		margin-inline: -0.25rem;
		color: var(--ink-3);
	}
	/* A finger cannot drag a row: it has the arrows. */
	@media (pointer: coarse) {
		.handle {
			display: none;
		}
	}
	.title {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.time {
		font-variant-numeric: tabular-nums;
	}
	.more {
		margin-top: 0.7rem;
	}
	.end {
		justify-content: flex-end;
		margin-top: 1.2rem;
	}
	@media (max-width: 62rem) {
		.columns {
			grid-template-columns: 1fr;
		}
	}
</style>
