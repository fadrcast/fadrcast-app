<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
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
		aria-label={listening ? 'Couper' : 'Écouter'}
	>
		{#if listening}
			<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="6" y="6" width="12" height="12" rx="2" /></svg>
		{:else}
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5.500v13l11-6.500z" /></svg>
		{/if}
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
		<input type="range" min="0" max="1" step="0.01" bind:value={volume} />
	</label>
</div>

<style>
	.player {
		display: flex;
		align-items: center;
		gap: 0.9rem;
		padding: 0.6rem 1rem;
		border-top: 1px solid var(--line);
		background: var(--surface);
	}
	.play {
		flex: none;
		display: grid;
		place-items: center;
		width: 2.6rem;
		height: 2.6rem;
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
	.play svg {
		width: 1.4rem;
		fill: currentColor;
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
	.volume input {
		width: 6.5rem;
		accent-color: var(--accent);
	}
	@media (max-width: 40rem) {
		.volume {
			display: none;
		}
	}
</style>
