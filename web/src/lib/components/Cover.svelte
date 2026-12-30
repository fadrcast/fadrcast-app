<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { live } from '#lib/live.svelte.ts';
	/** The image of a track, or else that of the station. */
	let { cover, size = 'small' }: { cover: string | null | undefined; size?: 'small' | 'large' } = $props();

	const shown = $derived(cover ?? live.now?.station.cover);
	let broken = $state<string | null>(null);
</script>

<!-- The title is always written next to it. -->
{#if shown && shown !== broken}
	<img
		class={size}
		src="/covers/{shown}{size === 'small' ? '-small' : ''}.jpg"
		alt=""
		loading="lazy"
		onerror={() => (broken = shown)}
	/>
{:else}
	<span class={size} aria-hidden="true">
		<svg viewBox="0 0 24 24">
			<path d="M9 18V6l11-2v12" /><circle cx="6.500" cy="18" r="2.500" /><circle
				cx="17.500"
				cy="16"
				r="2.500"
			/>
		</svg>
	</span>
{/if}

<style>
	img,
	span {
		display: grid;
		flex: none;
		place-items: center;
		aspect-ratio: 1;
		object-fit: cover;
		background: var(--sunken);
		color: var(--ink-3);
	}
	.small {
		width: 2.4rem;
		border-radius: var(--radius);
	}
	.large {
		width: 100%;
		border-radius: var(--radius);
	}
	svg {
		width: 45%;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.6;
	}
</style>
