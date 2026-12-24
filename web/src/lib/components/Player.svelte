<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Play from '@lucide/svelte/icons/play';
	import Square from '@lucide/svelte/icons/square';
	import Volume from '@lucide/svelte/icons/volume-2';
	import Cover from './Cover.svelte';
	import { clock, named } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { untrack } from 'svelte';

	let audio = $state<HTMLAudioElement>();
	let listening = $state(false);
	let volume = $state(0.8);

	const running = $derived(live.now?.engine.state === 'running');
	const onAir = $derived(live.now?.on_air ?? null);
	const elapsed = $derived(onAir ? Math.max(0, live.time - onAir.started_at) : 0);

	$effect(() => {
		if (audio) audio.volume = volume;
	});

	/** Leave for good: a paused stream would resume late, and count as someone listening. */
	function leave() {
		if (!audio || !listening) return;
		audio.removeAttribute('src');
		audio.load();
		listening = false;
	}

	// Another station: what is heard must be what is shown.
	const station = $derived(live.now?.station.id);
	$effect(() => {
		void station;
		return () => untrack(leave);
	});

	async function toggle() {
		if (!audio || !live.now) return;
		if (listening) return leave();
		audio.src = `${live.now.stream_url}?t=${Date.now()}`;
		listening = true;
		try {
			await audio.play();
		} catch {
			listening = false;
			toast('Impossible de lire le flux.', true);
		}
	}
</script>

<div class="player">
	<audio bind:this={audio} onended={() => (listening = false)}></audio>
	<button
		class="play"
		onclick={toggle}
		disabled={!running && !listening}
		aria-label={listening ? 'Arrêter l’écoute' : 'Écouter la station'}
		title={listening ? 'Arrêter l’écoute' : 'Écouter la station'}
	>
		{#if listening}<Square aria-hidden="true" />{:else}<Play aria-hidden="true" />{/if}
	</button>
	<Cover cover={onAir?.cover} />
	<div class="what">
		{#if onAir}
			<strong>{named(onAir)}</strong>
			<span class="muted">
				{clock(elapsed)}{#if onAir.duration_ms}&nbsp;/ {clock(onAir.duration_ms / 1000)}{/if}
			</span>
		{:else}
			<strong>{live.now?.station.name ?? 'Fadrcast'}</strong>
			<span class="muted">{running ? 'En attente du morceau' : 'Hors antenne'}</span>
		{/if}
	</div>
	<label class="volume">
		<span class="sr-only">Volume</span>
		<Volume aria-hidden="true" />
		<input type="range" min="0" max="1" step="0.01" bind:value={volume} />
	</label>
</div>

<style>
	.player {
		display: flex;
		align-items: center;
		gap: 0.9rem;
		padding: 0.55rem 1rem 0.55rem 1.1rem;
		border-top: 1px solid var(--line);
		background: var(--surface);
	}
	.play {
		flex: none;
		display: grid;
		place-items: center;
		width: max(2.6rem, var(--control));
		height: max(2.6rem, var(--control));
		border: 0;
		border-radius: 50%;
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
	.volume {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		width: 8.5rem;
		color: var(--ink-3);
	}
	@media (max-width: 40rem) {
		.volume {
			display: none;
		}
	}
</style>
