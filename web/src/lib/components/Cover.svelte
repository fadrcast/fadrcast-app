<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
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
		<Icon name="music_note" />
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
	span :global(.icon) {
		width: 55%;
		height: auto;
	}
</style>
