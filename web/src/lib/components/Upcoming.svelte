<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ArrowLeftRight from '@lucide/svelte/icons/arrow-left-right';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import X from '@lucide/svelte/icons/x';
	import type { Upcoming } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { at, kind, named } from '#lib/format.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import TrackList from './TrackList.svelte';

	let { upcoming, timezone, live }: { upcoming: Upcoming[]; timezone: string; live: boolean } = $props();

	let replacing = $state<Upcoming>();
	let busy = $state(false);

	async function change(method: 'PUT' | 'DELETE', id?: number, body?: { track_id: number }) {
		busy = true;
		replacing = undefined;
		await attempt(() => call(method, own(id === undefined ? '/upcoming' : `/upcoming/${id}`), body));
		busy = false;
	}

	const what = (item: Upcoming) =>
		item.kind === 'interruption' ? 'Interruption' : item.kind === 'clock' ? 'Clock' : kind(item.kind);
</script>

<section class="card">
	<div class="page-head">
		<h2>À suivre</h2>
		{#if upcoming.some((item) => item.id !== null)}
			<button class="button" disabled={busy} onclick={() => change('DELETE')}>
				<RefreshCw aria-hidden="true" /> Refaire la liste
			</button>
		{/if}
	</div>
	{#if upcoming.length}
		<p class="muted note">
			{live
				? 'Après le direct. Les interruptions prévues pendant le direct ne passent pas.'
				: 'Heures estimées : elles bougent si tu passes un titre ou si un direct commence.'}
		</p>
		<ol class="lines">
			{#each upcoming as item, index (item.id ?? `${item.kind} ${index}`)}
				<li class={{ turn: item.id !== null }}>
					{#if item.at !== null}<time class="muted">{at(item.at, timezone)}</time>{/if}
					<span class="grow">
						<span class="title">{named(item)}</span>
						{#if item.kind !== 'music'}<span class="tag">{what(item)}</span>{/if}
						{#if item.on_time}<span class="tag">Heure pile</span>{/if}
						{#if item.by_hand}<span class="tag">Choisi à la main</span>{/if}
						{#if item.is_cut}<span class="tag">Sera coupé</span>{/if}
						{#if item.playlist}<small class="muted">{item.playlist}</small>{/if}
					</span>
					{#if item.id !== null}
						<span class="icons">
							<button
								class="button button--quiet button--icon"
								disabled={busy}
								onclick={() => (replacing = item)}
								aria-label="Remplacer {item.title}"
								title="Remplacer"
							>
								<ArrowLeftRight aria-hidden="true" />
							</button>
							<button
								class="button button--quiet button--icon"
								disabled={busy}
								onclick={() => change('DELETE', item.id ?? undefined)}
								aria-label="Retirer {item.title}"
								title="Retirer"
							>
								<X aria-hidden="true" />
							</button>
						</span>
					{/if}
				</li>
			{/each}
		</ol>
	{:else}
		<p class="empty">La suite s’affiche dès qu’un titre est à l’antenne.</p>
	{/if}
</section>

{#if replacing}
	{const item = $derived(replacing)}
	<TrackList
		title="Remplacer « {item.title} »"
		category="music"
		categories={['music', 'jingle', 'podcast']}
		onclose={() => (replacing = undefined)}
		onchoose={(track) => change('PUT', item.id ?? undefined, { track_id: track.id })}
	/>
{/if}

<style>
	.note {
		margin-bottom: 0.7rem;
	}
	li {
		flex-wrap: nowrap;
	}
	/* After each one, never before: a tag that wraps starts right under the title. */
	.title,
	.tag {
		margin-right: 0.3rem;
	}
	time {
		flex: none;
		font-variant-numeric: tabular-nums;
	}
	.lines .grow {
		flex: 1;
	}
	li:not(.turn) .title {
		color: var(--ink-2);
	}
	small {
		display: block;
		font-size: 0.87rem;
	}
	.empty {
		padding: 1rem 0;
		text-align: left;
	}
</style>
