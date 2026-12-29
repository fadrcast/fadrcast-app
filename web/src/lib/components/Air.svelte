<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Track } from '#lib/api.ts';
	import type { Day } from '#lib/dates.ts';
	import { adState, describe } from '#lib/periods.ts';

	/** When a file may go on air, and the way to change it. */
	let { track, day, onclick }: { track: Track; day: Day; onclick: () => void } = $props();
	const STATES = { current: 'En cours', upcoming: 'À venir', over: 'Terminée' };
	const state = $derived(adState(track.periods, day));
</script>

<button
	class="air"
	{onclick}
	aria-label="Diffusion de {track.title}"
	title={track.category === 'ad' ? 'Régler les périodes de diffusion' : 'Régler les dates de diffusion'}
>
	{#if track.periods.length}
		<span class={['tag', `tag--${state}`]}>{STATES[state]}</span>
	{:else}
		<span class="tag">Sans limite</span>
	{/if}
	{#each track.periods as period, index (index)}
		<span class="muted">{describe(period, day)}</span>
	{/each}
</button>

<style>
	.air {
		display: grid;
		justify-items: start;
		gap: 0.15rem;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		font: inherit;
		font-size: 0.87rem;
		text-align: left;
		cursor: pointer;
	}
	.air:hover .muted {
		text-decoration: underline;
	}
	.tag--current {
		color: var(--good);
	}
	@media (max-width: 48rem) {
		.muted {
			display: none;
		}
	}
</style>
