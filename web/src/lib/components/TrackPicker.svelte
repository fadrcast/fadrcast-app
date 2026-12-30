<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Pause from '@lucide/svelte/icons/pause';
	import Play from '@lucide/svelte/icons/play';
	import X from '@lucide/svelte/icons/x';
	import type { Category, Track } from '#lib/api.ts';
	import { clock, kind, playable } from '#lib/format.ts';
	import { listening } from '#lib/listening.svelte.ts';
	import TrackList from './TrackList.svelte';

	let {
		label,
		value = $bindable(),
		category,
		optional = false,
		hint,
		error
	}: {
		label: string;
		value: Track | null;
		/** The files it opens on. */
		category: Category;
		optional?: boolean;
		hint?: string;
		error?: string;
	} = $props();

	let open = $state(false);
	const id = $props.id();
	const heard = $derived(!!value && listening.track?.id === value.id && listening.playing);
</script>

<div
	class="field"
	role="group"
	aria-labelledby="{id}-label"
	aria-describedby={error || hint ? `${id}-help` : null}
>
	<span id="{id}-label">{label}</span>
	{#if value}
		{const track = $derived(value)}
		<div class="chosen">
			<button
				class={['button button--quiet button--icon', { heard }]}
				type="button"
				disabled={!playable(track)}
				onclick={() => listening.file(track)}
				aria-label="{heard ? 'Mettre en pause' : 'Écouter'} {track.title}"
				title={heard ? 'Mettre en pause' : 'Écouter'}
			>
				{#if heard}<Pause aria-hidden="true" />{:else}<Play aria-hidden="true" />{/if}
			</button>
			<span class="name">
				<strong>{track.title}</strong>
				<small>
					{#if track.missing}<span class="tag tag--bad">Absent</span>
					{:else if track.error}<span class="tag tag--bad">Illisible</span>{/if}
					{[track.artist, kind(track.category), clock(track.duration_ms / 1000)].filter(Boolean).join(' · ')}
				</small>
			</span>
			<button class="button" type="button" onclick={() => (open = true)} aria-label="Changer : {label}">
				Changer
			</button>
			{#if optional}
				<button
					class="button button--quiet button--icon"
					type="button"
					onclick={() => (value = null)}
					aria-label="Retirer : {label}"
					title="Retirer"
				>
					<X aria-hidden="true" />
				</button>
			{/if}
		</div>
	{:else}
		<button
			class="button choose"
			type="button"
			data-invalid={error ? '' : undefined}
			onclick={() => (open = true)}
			aria-label="Choisir un fichier : {label}"
		>
			Choisir un fichier
		</button>
	{/if}
	{#if error}<span class="error" id="{id}-help" role="alert">{error}</span>
	{:else if hint}<small id="{id}-help">{hint}</small>{/if}
</div>

{#if open}
	<TrackList
		title={label.replace(/ \(.*\)$/, '')}
		category={value?.category ?? category}
		chosen={value?.id}
		onclose={() => (open = false)}
		onchoose={(track) => {
			value = track;
			open = false;
		}}
	/>
{/if}

<style>
	.chosen {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.35rem;
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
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
	strong {
		font-weight: 600;
	}
	.name small {
		font-size: 0.87rem;
	}
	.chosen .button {
		flex: none;
	}
	.heard {
		color: var(--accent) !important;
	}
	.choose {
		justify-self: start;
	}
	.choose[data-invalid] {
		border-color: var(--critical);
	}
</style>
