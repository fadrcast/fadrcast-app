<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Check from '@lucide/svelte/icons/check';
	import Pause from '@lucide/svelte/icons/pause';
	import Play from '@lucide/svelte/icons/play';
	import Search from '@lucide/svelte/icons/search';
	import type { Category, Counts, Track } from '#lib/api.ts';
	import { get, type Page } from '#lib/client.ts';
	import { ALL_CATEGORIES, CATEGORIES, clock, count, kind } from '#lib/format.ts';
	import { listening } from '#lib/listening.svelte.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import Dialog from './Dialog.svelte';
	import Pager from './Pager.svelte';

	let {
		title,
		category,
		categories,
		chosen,
		onchoose,
		onclose
	}: {
		title: string;
		/** The one it opens on, unless it is empty. */
		category: Category;
		/** When some would be refused: only these. */
		categories?: Category[];
		/** The one chosen so far. */
		chosen?: number;
		onchoose: (track: Track) => void;
		onclose: () => void;
	} = $props();

	// svelte-ignore state_referenced_locally
	let shown = $state<Category | ''>(category);
	let search = $state('');
	let number = $state(1);
	let counts = $state<Counts>();
	let page = $state<Page<Track>>();
	let list = $state<HTMLElement>();
	/** The last file heard from here: it stops with this list. */
	let tried: number | undefined;
	let request = 0;
	/** With a finger, the keyboard would cover half of the list. */
	const mouse = matchMedia('(pointer: fine)').matches;

	attempt(async () => {
		counts = await get<Counts>(own('/library/categories'));
		if (shown && !counts[shown] && !categories) shown = '';
	});

	$effect(() => {
		const query = new URLSearchParams({ state: 'playable', sort: 'title', page: String(number) });
		if (shown) query.set('category', shown);
		if (search.trim()) query.set('search', search.trim());
		const mine = ++request;
		const timer = setTimeout(
			() =>
				attempt(async () => {
					const answer = await get<Page<Track>>(own(`/tracks?${query}`));
					// A slower, older answer must not replace a newer one.
					if (mine !== request) return;
					page = answer;
					list?.scrollTo(0, 0);
				}),
			search ? 200 : 0
		);
		return () => clearTimeout(timer);
	});

	$effect(() => () => {
		if (listening.track?.id === tried) listening.stop();
	});

	const tabs = $derived([
		...(categories ? [] : [{ key: '' as const, name: 'Tous' }]),
		...(categories ?? ALL_CATEGORIES)
			.filter((name) => !counts || counts[name])
			.map((key) => ({
				key,
				name: CATEGORIES[key].name
			}))
	]);

	function hear(track: Track) {
		tried = track.id;
		listening.file(track);
	}
</script>

<Dialog {title} {onclose}>
	<div class="picker">
		<div class="search">
			<Search aria-hidden="true" />
			<!-- Enter would send the form around this list. -->
			<!-- svelte-ignore a11y_autofocus -->
			<input
				class="input"
				type="search"
				autofocus={mouse}
				placeholder="Titre, artiste, album ou fichier"
				aria-label="Rechercher"
				bind:value={search}
				oninput={() => (number = 1)}
				onkeydown={(event) => event.key === 'Enter' && event.preventDefault()}
			/>
		</div>
		<div class="tabs" role="group" aria-label="Catégories">
			{#each tabs as { key, name } (key)}
				<button
					type="button"
					aria-current={key === shown ? 'true' : undefined}
					onclick={() => ((shown = key), (number = 1))}
				>
					{name}
					{#if key && counts}<span class="muted">{counts[key].toLocaleString('fr-FR')}</span>{/if}
				</button>
			{/each}
		</div>
		<ul bind:this={list}>
			{#each page?.data ?? [] as track (track.id)}
				{const heard = $derived(listening.track?.id === track.id && listening.playing)}
				<li class={{ chosen: track.id === chosen }}>
					<button
						class={['button button--quiet button--icon', { heard }]}
						type="button"
						onclick={() => hear(track)}
						aria-label="{heard ? 'Mettre en pause' : 'Écouter'} {track.title}"
						title={heard ? 'Mettre en pause' : 'Écouter'}
					>
						{#if heard}<Pause aria-hidden="true" />{:else}<Play aria-hidden="true" />{/if}
					</button>
					<button
						class="track"
						type="button"
						aria-current={track.id === chosen ? 'true' : undefined}
						onclick={() => onchoose(track)}
					>
						<span class="name">
							<span>{track.title}</span>
							<small class="muted">
								{[track.artist, shown ? null : kind(track.category)].filter(Boolean).join(' · ') ||
									track.path.split('/').at(-1)}
							</small>
						</span>
						{#if track.id === chosen}<Check aria-hidden="true" />{/if}
						<span class="number muted">{clock(track.duration_ms / 1000)}</span>
					</button>
				</li>
			{:else}
				{#if page}
					<li class="empty">
						{search.trim() ? 'Aucun fichier ne correspond.' : 'La bibliothèque est vide.'}
					</li>
				{/if}
			{/each}
		</ul>
		{#if page}<Pager total={count(page.total, 'fichier')} last={page.last_page} bind:number />{/if}
	</div>
</Dialog>

<style>
	.picker {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.5rem;
	}
	/* Always as high, whatever is found: the window does not move under the pointer. */
	ul {
		height: min(26rem, calc(100dvh - 17rem));
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	li:not(.empty) {
		display: flex;
		align-items: center;
		border-radius: var(--radius);
	}
	li:not(.empty):hover {
		background: var(--sunken);
	}
	.chosen {
		background: var(--accent-wash);
	}
	li > .button {
		flex: none;
	}
	.heard {
		color: var(--accent) !important;
	}
	.track {
		display: flex;
		flex: 1;
		align-items: center;
		gap: 0.6rem;
		min-width: 0;
		min-height: 3.1rem;
		padding: 0.3rem 0.6rem 0.3rem 0.3rem;
		border: 0;
		border-radius: var(--radius);
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.track:focus-visible {
		outline-offset: -2px;
	}
	.track > :global(.lucide) {
		flex: none;
		color: var(--accent);
	}
	.name {
		display: grid;
		flex: 1;
		min-width: 0;
		line-height: 1.35;
	}
	.name > * {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.name small,
	.number {
		font-size: 0.87rem;
	}
	.picker > :global(.pager) {
		margin-top: 0;
	}
</style>
