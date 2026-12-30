<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Pause from '@lucide/svelte/icons/pause';
	import Play from '@lucide/svelte/icons/play';
	import RadioTower from '@lucide/svelte/icons/radio-tower';
	import Square from '@lucide/svelte/icons/square';
	import Volume from '@lucide/svelte/icons/volume-2';
	import Cover from './Cover.svelte';
	import { clock, named } from '#lib/format.ts';
	import { listening } from '#lib/listening.svelte.ts';
	import { live } from '#lib/live.svelte.ts';
	import { untrack } from 'svelte';

	const running = $derived(live.now?.engine.state === 'running');
	const onAir = $derived(live.now?.on_air ?? null);
	const elapsed = $derived(onAir ? Math.max(0, live.time - onAir.started_at) : 0);
	const track = $derived(listening.track);
	const duration = $derived((track?.duration_ms ?? 0) / 1000);
	const action = $derived(
		track
			? listening.playing
				? 'Mettre en pause'
				: 'Reprendre la lecture'
			: listening.playing
				? 'Arrêter l’écoute'
				: 'Écouter la station'
	);

	// Another station: what is heard must be what is shown.
	const station = $derived(live.now?.station.id);
	$effect(() => {
		void station;
		return () => untrack(() => listening.stop());
	});
</script>

<div class="player">
	<button
		class="play"
		onclick={() => listening.toggle()}
		disabled={!track && !running && !listening.playing}
		aria-label={action}
		title={action}
	>
		{#if !listening.playing}
			<Play aria-hidden="true" />
		{:else if track}
			<Pause aria-hidden="true" />
		{:else}
			<Square aria-hidden="true" />
		{/if}
	</button>
	<Cover cover={track ? track.cover : onAir?.cover} />
	<div class="what">
		{#if track}
			<strong>{named(track)}</strong>
			<span class="muted position">
				<span>{clock(listening.elapsed)}</span>
				<input
					type="range"
					min="0"
					max={duration}
					step="0.1"
					aria-label="Position dans le fichier"
					aria-valuetext="{clock(listening.elapsed)} sur {clock(duration)}"
					value={listening.elapsed}
					oninput={(event) => listening.seek(event.currentTarget.valueAsNumber)}
				/>
				<span>{clock(duration)}</span>
			</span>
		{:else if onAir}
			<strong>{named(onAir)}</strong>
			<span class="muted">
				{clock(elapsed)}{#if onAir.duration_ms}&nbsp;/ {clock(onAir.duration_ms / 1000)}{/if}
			</span>
		{:else}
			<strong>{live.now?.station.name ?? 'Fadrcast'}</strong>
			<span class="muted">{running ? 'En attente du morceau' : 'Hors antenne'}</span>
		{/if}
	</div>
	{#if track}
		<button
			class="button radio"
			onclick={() => listening.station()}
			aria-label={running ? 'Revenir à la radio' : 'Fermer le fichier'}
			title={running ? 'Revenir à la radio' : 'Fermer le fichier'}
		>
			<RadioTower aria-hidden="true" /><span>{running ? 'Revenir à la radio' : 'Fermer'}</span>
		</button>
	{/if}
	<label class="volume">
		<span class="sr-only">Volume</span>
		<Volume aria-hidden="true" />
		<input type="range" min="0" max="1" step="0.01" bind:value={listening.volume} />
	</label>
</div>

<style>
	.player {
		display: flex;
		align-items: center;
		gap: 0.9rem;
		padding: 0.55rem var(--gutter);
		border-top: 1px solid var(--line);
		background: var(--page);
	}
	.play {
		flex: none;
		display: grid;
		place-items: center;
		width: max(2.6rem, var(--control));
		height: max(2.6rem, var(--control));
		border: 0;
		border-radius: var(--radius);
		background: var(--accent);
		color: var(--accent-ink);
		cursor: pointer;
	}
	.play:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
	.play:hover:not(:disabled) {
		background: color-mix(in oklab, var(--accent) 88%, var(--ink));
	}
	.play :global(.lucide) {
		fill: currentColor;
	}
	/* A triangle looks centred a little to the right. */
	.play :global(.lucide-play) {
		translate: 1px 0;
	}
	.what {
		display: grid;
		flex: 1;
		min-width: 0;
		line-height: 1.3;
	}
	.what strong {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.what span {
		font-size: 0.87rem;
		font-variant-numeric: tabular-nums;
	}
	.position {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}
	.position input {
		flex: 1;
		min-width: 0;
		max-width: 32rem;
		height: 1.1rem;
	}
	.radio {
		flex: none;
	}
	.volume {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		width: 8.5rem;
		color: var(--ink-3);
	}
	@media (max-width: 40rem) {
		.volume,
		.radio span {
			display: none;
		}
		.radio {
			width: var(--control);
			padding: 0;
		}
	}
</style>
