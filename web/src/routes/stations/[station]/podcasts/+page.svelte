<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import { goto } from '$app/navigation';
	import type { PodcastPreview, PodcastSummary } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Cover from '#lib/components/Cover.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import PodcastRules from '#lib/components/PodcastRules.svelte';
	import { count, date } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { own } from '#lib/station.svelte.ts';

	let podcasts = $state<PodcastSummary[]>();
	let adding = $state(false);
	let preview = $state<PodcastPreview | null>(null);
	let form = $state({ url: '', keep: 10 as number | null, days: null as number | null });
	const timezone = $derived(live.now?.station.timezone ?? 'UTC');

	const load = async () => (podcasts = await get<PodcastSummary[]>(own('/podcasts')));
	attempt(load);
	$effect(() => {
		if (!podcasts?.some((podcast) => podcast.is_busy)) return;
		const timer = setTimeout(() => attempt(load), 2000);
		return () => clearTimeout(timer);
	});

	function open() {
		preview = null;
		form = { url: '', keep: 10, days: null };
		adding = true;
	}

	async function submit() {
		if (!preview) {
			preview = await call<PodcastPreview>('POST', own('/podcasts/preview'), { url: form.url });
			return;
		}
		const podcast = await call<PodcastSummary>('POST', own('/podcasts'), form);
		await goto(own(`/podcasts/${podcast.id}`));
	}
</script>

<svelte:head><title>Podcasts · Fadrcast</title></svelte:head>

<div class="page">
	<header class="page-head">
		<h1>Podcasts</h1>
		<button class="button button--primary" onclick={open}>
			<Plus aria-hidden="true" /> Suivre un podcast
		</button>
	</header>
	{#if podcasts?.length}
		<ul class="list">
			{#each podcasts as podcast (podcast.id)}
				<li>
					<a class="card" href={own(`/podcasts/${podcast.id}`)}>
						<Cover cover={podcast.cover} />
						<div>
							<h2>{podcast.title}</h2>
							<p class="muted">
								{count(podcast.received, 'épisode')}
								{#if podcast.last_at}<br />Dernier : {date(podcast.last_at, timezone)}{/if}
							</p>
							{#if podcast.is_busy}
								<span class="tag">Relève en cours…</span>
							{:else if podcast.error}
								<span class="tag tag--bad">Flux en panne</span>
							{:else if podcast.expected}
								<span class="tag tag--bad">
									{count(podcast.expected, 'épisode manquant', 'épisodes manquants')}
								</span>
							{/if}
						</div>
					</a>
				</li>
			{/each}
		</ul>
	{:else if podcasts}
		<p class="card empty">
			Aucun podcast suivi. Donne l’adresse de son flux RSS : ses épisodes arriveront tout seuls, dans une
			playlist à son nom.
		</p>
	{/if}
</div>

{#if adding}
	<Dialog title="Suivre un podcast" onclose={() => (adding = false)}>
		<Form {submit} label={preview ? 'Suivre ce podcast' : 'Chercher'}>
			{#snippet children({ errors })}
				<Field
					label="Adresse du flux RSS"
					type="url"
					inputmode="url"
					placeholder="https://…/feed.xml"
					hint="Donnée par l’hébergeur du podcast."
					bind:value={form.url}
					oninput={() => (preview = null)}
					error={errors.url}
				/>
				{#if preview}
					<section>
						<h3>{preview.title || 'Podcast sans titre'}</h3>
						<p class="muted">{count(preview.episodes, 'épisode')} dans le flux, dont :</p>
						<ul>
							{#each preview.last as episode, index (index)}
								<li>
									<span>{episode.title || 'Sans titre'}</span>
									{#if episode.published_at}
										<span class="muted">{date(episode.published_at, timezone)}</span>
									{/if}
								</li>
							{/each}
						</ul>
					</section>
					<PodcastRules bind:keep={form.keep} bind:days={form.days} {errors} />
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{/if}

<style>
	.list {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(19rem, 100%), 1fr));
		gap: 0.9rem;
	}
	a {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		align-items: start;
		gap: 0.9rem;
		height: 100%;
		text-decoration: none;
	}
	a:hover {
		border-color: var(--line-strong);
	}
	a:hover h2 {
		text-decoration: underline;
		text-underline-offset: 0.2em;
	}
	h2 {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.tag {
		margin-top: 0.6rem;
	}
	section {
		padding: 0.9rem;
		border: 1px solid var(--line);
		border-radius: 8px;
	}
	section ul {
		display: grid;
		gap: 0.3rem;
		margin-top: 0.5rem;
		font-size: 0.87rem;
	}
	section li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 0.8rem;
	}
</style>
