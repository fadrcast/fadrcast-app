<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import CalendarClock from '@lucide/svelte/icons/calendar-clock';
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import Pause from '@lucide/svelte/icons/pause';
	import Play from '@lucide/svelte/icons/play';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { PodcastDetails, Track } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Air from '#lib/components/Air.svelte';
	import Confirm from '#lib/components/Confirm.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Form from '#lib/components/Form.svelte';
	import Periods from '#lib/components/Periods.svelte';
	import PodcastRules from '#lib/components/PodcastRules.svelte';
	import { today } from '#lib/dates.ts';
	import { at, clock, count, date, playable } from '#lib/format.ts';
	import { listening } from '#lib/listening.svelte.ts';
	import { live } from '#lib/live.svelte.ts';
	import { french } from '#lib/messages.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	const url = $derived(own(`/podcasts/${page.params.id}`));
	let podcast = $state<PodcastDetails>();
	let dialog = $state<'rules' | 'leave' | null>(null);
	let rules = $state({ keep: null as number | null, days: null as number | null });
	let files = $state(false);
	let timed = $state<Track | null>(null);
	const timezone = $derived(live.now?.station.timezone ?? 'UTC');
	const day = $derived(today(timezone));

	const load = async () => (podcast = await get<PodcastDetails>(url));
	$effect(() => {
		void url;
		attempt(load);
	});
	$effect(() => {
		if (!podcast?.is_busy) return;
		const timer = setTimeout(() => attempt(load), 2000);
		return () => clearTimeout(timer);
	});

	const check = () => attempt(async () => (podcast = await call<PodcastDetails>('POST', `${url}/check`)));
	const restore = () =>
		attempt(async () => (podcast = await call<PodcastDetails>('POST', `${url}/playlist`)), 'Playlist créée.');

	async function save() {
		podcast = await call<PodcastDetails>('PUT', url, rules);
		dialog = null;
		toast('Réglages enregistrés.');
	}

	const leave = () =>
		attempt(async () => {
			await call('DELETE', `${url}?episodes=${files}`);
			await goto(own('/podcasts'));
		}, 'Ce podcast n’est plus suivi.');
</script>

<svelte:head><title>{podcast?.title ?? 'Podcast'} · Fadrcast</title></svelte:head>

{#if podcast}
	<div class="page">
		<header class="page-head">
			<div>
				<a class="back" href={own('/podcasts')}><ChevronLeft aria-hidden="true" />Podcasts</a>
				<h1>{podcast.title}</h1>
			</div>
			<div class="row">
				<button class="button" onclick={check} disabled={podcast.is_busy}>
					<RefreshCw aria-hidden="true" />
					{podcast.is_busy ? 'Relève en cours…' : 'Relever maintenant'}
				</button>
				<button
					class="button"
					onclick={() => {
						rules = { keep: podcast!.keep, days: podcast!.days };
						dialog = 'rules';
					}}
				>
					Régler
				</button>
				<button
					class="button button--danger"
					onclick={() => {
						files = false;
						dialog = 'leave';
					}}
				>
					Ne plus suivre
				</button>
			</div>
		</header>

		<section class="card">
			{#if podcast.error}
				<p class="alarm" role="status">
					{french(podcast.error)} Les épisodes déjà là restent, et le flux est relu tous les quarts d’heure.
				</p>
			{/if}
			<dl>
				<dt>Flux</dt>
				<dd>{podcast.url}</dd>
				<dt>Playlist</dt>
				<dd>
					{#if podcast.playlist}
						<a href={own(`/playlists/${podcast.playlist_id}`)}>{podcast.playlist}</a>
					{:else}
						Supprimée. <button class="link" onclick={restore}>En créer une autre</button>
					{/if}
				</dd>
				<dt>Épisodes gardés</dt>
				<dd>
					{podcast.keep === null
						? 'Tous'
						: podcast.keep === 1
							? 'Le dernier'
							: `Les ${podcast.keep} derniers`}{#if podcast.days}, à l’antenne pendant
						{count(podcast.days, 'jour')} après leur publication{/if}
				</dd>
				<dt>Dernière relève</dt>
				<dd>
					{podcast.checked_at
						? at(podcast.checked_at, timezone, { day: 'numeric', month: 'long' })
						: 'En cours'}
				</dd>
			</dl>
		</section>

		<section class="card">
			{#if podcast.episodes.length}
				<div class="table-wrap">
					<table class="table">
						<thead>
							<tr>
								<th>Épisode</th>
								<th class="wide">Publié</th>
								<th class="wide air">Diffusion</th>
								<th class="number">Durée</th>
								<th class="wide"><span class="sr-only">Actions</span></th>
							</tr>
						</thead>
						<tbody>
							{#each podcast.episodes as { id, title, published_at, track, is_deleted, error } (id)}
								{const heard = $derived(!!track && listening.track?.id === track.id && listening.playing)}
								<tr>
									<td>
										<div class="title">
											<button
												class={['button button--quiet button--icon hear', { heard }]}
												disabled={!track || !playable(track)}
												onclick={() => listening.file(track!)}
												aria-label="{heard ? 'Mettre en pause' : 'Écouter'} {title}"
												title={heard ? 'Mettre en pause' : 'Écouter'}
											>
												{#if heard}<Pause aria-hidden="true" />{:else}<Play aria-hidden="true" />{/if}
											</button>
											<span class="name">
												{track?.title ?? title}
												{#if track?.missing}<span class="tag tag--bad">Absent</span>{/if}
												{#if track?.error}<span class="tag tag--bad" title={track.error}>Illisible</span>{/if}
												{#if error}
													<span class="problem">{french(error)}</span>
												{:else if is_deleted}
													<span class="tag">Supprimé</span>
												{:else if !track}
													<span class="tag">En attente</span>
												{/if}
											</span>
										</div>
									</td>
									<td class="wide date">{date(published_at, timezone)}</td>
									<td class="wide air">
										{#if track}<Air {track} {day} onclick={() => (timed = track)} />{:else}–{/if}
									</td>
									<td class="number">{track && playable(track) ? clock(track.duration_ms / 1000) : '–'}</td>
									<td class="wide">
										<div class="icons">
											{#if track}
												<button
													class="button button--quiet button--icon"
													onclick={() => (timed = track)}
													aria-label="Régler les dates de diffusion de {title}"
													title="Dates de diffusion"
												>
													<CalendarClock aria-hidden="true" />
												</button>
											{/if}
										</div>
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{:else}
				<p class="empty">{podcast.is_busy ? 'Les épisodes arrivent…' : 'Aucun épisode pour l’instant.'}</p>
			{/if}
		</section>
	</div>

	{#if dialog === 'rules'}
		<Dialog title="Régler le podcast" onclose={() => (dialog = null)}>
			<Form submit={save} label="Enregistrer">
				{#snippet children({ errors })}
					<PodcastRules bind:keep={rules.keep} bind:days={rules.days} {errors} />
					{#if rules.days !== podcast!.days}
						<p class="muted">
							Ce délai s’applique à tous les épisodes et remplace les dates réglées à la main.
						</p>
					{/if}
				{/snippet}
			</Form>
		</Dialog>
	{:else if dialog === 'leave'}
		<Confirm
			title="Ne plus suivre « {podcast.title} » ?"
			label="Ne plus suivre"
			onconfirm={leave}
			onclose={() => (dialog = null)}
		>
			<p>Les nouveaux épisodes n’arriveront plus.</p>
			<label class="check">
				<input type="checkbox" bind:checked={files} />
				<span>
					Supprimer aussi ses épisodes et sa playlist
					<small>Les clocks et les interruptions qui les diffusent les perdront. C’est définitif.</small>
				</span>
			</label>
		</Confirm>
	{/if}

	{#if timed}
		<Periods
			track={timed}
			onclose={() => (timed = null)}
			onsaved={() => {
				timed = null;
				toast('Dates enregistrées.');
				attempt(load);
			}}
		/>
	{/if}
{/if}

<style>
	dl {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.4rem 1.5rem;
		margin: 0;
	}
	dt {
		color: var(--ink-2);
	}
	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.alarm {
		margin-bottom: 0.9rem;
		color: var(--critical);
	}
	.link {
		padding: 0;
		border: 0;
		background: none;
		font: inherit;
		color: inherit;
		text-decoration: underline;
		cursor: pointer;
	}
	.title {
		display: flex;
		align-items: center;
		gap: 0.7rem;
	}
	.hear {
		flex: none;
		margin-inline: -0.35rem;
	}
	.heard {
		color: var(--accent) !important;
	}
	.name {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.problem {
		display: block;
		font-size: 0.87rem;
		color: var(--critical);
	}
	.date {
		white-space: nowrap;
	}
	td.air {
		width: 13rem;
	}
	@media (max-width: 48rem) {
		.wide {
			display: none;
		}
		dl {
			grid-template-columns: minmax(0, 1fr);
			gap: 0.1rem;
		}
		dd {
			margin-bottom: 0.6rem;
		}
	}
</style>
