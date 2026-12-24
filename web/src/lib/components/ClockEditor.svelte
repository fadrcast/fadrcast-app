<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ArrowDown from '@lucide/svelte/icons/arrow-down';
	import ArrowUp from '@lucide/svelte/icons/arrow-up';
	import GripVertical from '@lucide/svelte/icons/grip-vertical';
	import Plus from '@lucide/svelte/icons/plus';
	import X from '@lucide/svelte/icons/x';
	import type { ClockDetails, StepMode, Summary } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { COLOURS, colour } from '#lib/clocks.ts';
	import { ALL_CATEGORIES, CATEGORIES, clock as duration } from '#lib/format.ts';
	import { own } from '#lib/station.svelte.ts';
	import Dialog from './Dialog.svelte';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	let {
		clock,
		playlists,
		onclose,
		onsaved
	}: {
		/** Nothing: a new one. */
		clock: ClockDetails | null;
		playlists: Summary[];
		onclose: () => void;
		onsaved: (clock: ClockDetails) => void;
	} = $props();

	type Row = { key: number; playlist_id: number; count: number; mode: StepMode };
	let last = 0;
	const row = (playlist_id: number, count = 1, mode: StepMode = 'shuffle'): Row => ({
		key: ++last,
		playlist_id,
		count,
		mode
	});
	// svelte-ignore state_referenced_locally
	let form = $state({
		name: clock?.name ?? '',
		color: clock?.color ?? 1 + Math.floor(Math.random() * COLOURS),
		steps: (clock?.steps ?? []).map((step) => row(step.playlist_id, step.count, step.mode))
	});
	let dragged = $state<number | null>(null);

	const groups = $derived(
		ALL_CATEGORIES.map((category) => ({
			name: CATEGORIES[category].name,
			playlists: playlists.filter((playlist) => playlist.category === category)
		})).filter((group) => group.playlists.length)
	);
	const average = (id: number) => {
		const playlist = playlists.find((playlist) => playlist.id === id);
		const playable = playlist ? playlist.tracks_count - playlist.unplayable_count : 0;
		return playable ? playlist!.duration_ms / playlist!.tracks_count : 0;
	};
	const round = $derived(
		form.steps.reduce((sum, step) => sum + (step.count || 0) * average(step.playlist_id), 0)
	);

	function move(from: number, to: number) {
		if (to < 0 || to >= form.steps.length || from === to) return;
		form.steps.splice(to, 0, ...form.steps.splice(from, 1));
	}

	async function save() {
		const steps = form.steps.map(({ playlist_id, count, mode }) => ({ playlist_id, count, mode }));
		const body = { name: form.name, color: form.color, steps };
		onsaved(
			await (clock
				? call<ClockDetails>('PUT', own(`/clocks/${clock.id}`), body)
				: call<ClockDetails>('POST', own('/clocks'), body))
		);
	}
</script>

<Dialog title={clock ? 'Modifier la clock' : 'Nouvelle clock'} {onclose}>
	<Form submit={save} label="Enregistrer">
		{#snippet children({ errors })}
			{const wrong = $derived(Object.entries(errors).find(([name]) => name.startsWith('steps'))?.[1])}
			<Field label="Nom" bind:value={form.name} error={errors.name} />
			<fieldset>
				<legend>Couleur</legend>
				<div class="row">
					{#each { length: COLOURS }, index}
						<input
							type="radio"
							name="color"
							aria-label="Couleur {index + 1}"
							value={index + 1}
							bind:group={form.color}
							style:--colour={colour(index + 1)}
						/>
					{/each}
				</div>
			</fieldset>
			<fieldset>
				<legend>Étapes</legend>
				{#if form.steps.length}
					<ol>
						{#each form.steps as step, index (step.key)}
							<li
								class={{ dragged: dragged === index }}
								ondragover={(event) => {
									if (dragged === null) return;
									event.preventDefault();
									move(dragged, index);
									dragged = index;
								}}
								ondrop={(event) => event.preventDefault()}
							>
								<span
									class="handle"
									role="img"
									aria-label="Glisser l’étape"
									draggable="true"
									ondragstart={(event) => {
										dragged = index;
										event.dataTransfer!.effectAllowed = 'move';
										event.dataTransfer!.setDragImage(event.currentTarget.parentElement!, 10, 10);
									}}
									ondragend={() => (dragged = null)}
								>
									<GripVertical aria-hidden="true" />
								</span>
								<input
									class="input count"
									type="number"
									min="1"
									max="1440"
									aria-label="Nombre de titres"
									bind:value={step.count}
								/>
								<select class="input" aria-label="Playlist" bind:value={step.playlist_id}>
									{#each groups as group (group.name)}
										<optgroup label={group.name}>
											{#each group.playlists as { id, name } (id)}<option value={id}>{name}</option>{/each}
										</optgroup>
									{/each}
								</select>
								<select class="input mode" aria-label="Ordre" bind:value={step.mode}>
									<option value="shuffle">Au hasard</option>
									<option value="sequential">Dans l’ordre</option>
								</select>
								<span class="icons">
									<button
										class="button button--quiet button--icon"
										type="button"
										disabled={index === 0}
										onclick={() => move(index, index - 1)}
										aria-label="Monter l’étape {index + 1}"
									>
										<ArrowUp aria-hidden="true" />
									</button>
									<button
										class="button button--quiet button--icon"
										type="button"
										disabled={index === form.steps.length - 1}
										onclick={() => move(index, index + 1)}
										aria-label="Descendre l’étape {index + 1}"
									>
										<ArrowDown aria-hidden="true" />
									</button>
									<button
										class="button button--quiet button--icon"
										type="button"
										onclick={() => form.steps.splice(index, 1)}
										aria-label="Retirer l’étape {index + 1}"
									>
										<X aria-hidden="true" />
									</button>
								</span>
							</li>
						{/each}
					</ol>
				{/if}
				{#if wrong}<p class="error">{wrong}</p>{/if}
				{#if playlists.length}
					<div class="row foot">
						<button
							class="button"
							type="button"
							onclick={() => form.steps.push(row(form.steps.at(-1)?.playlist_id ?? playlists[0]!.id))}
						>
							<Plus aria-hidden="true" /> Ajouter une étape
						</button>
						{#if round}<span class="muted">Un tour dure environ {duration(round / 1000)}.</span>{/if}
					</div>
				{:else}
					<p class="muted">
						Une étape joue une playlist : <a href={own('/playlists')}>crées-en une</a> d’abord.
					</p>
				{/if}
			</fieldset>
		{/snippet}
	</Form>
</Dialog>

<style>
	fieldset {
		min-width: 0;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 0.3rem;
		padding: 0;
		font-weight: 550;
		font-size: 0.9rem;
	}
	input[type='radio'] {
		width: 1.6rem;
		height: 1.6rem;
		margin: 0;
		border-radius: 50%;
		background: var(--colour);
		appearance: none;
		cursor: pointer;
	}
	input[type='radio']:checked {
		outline: 2px solid var(--ink);
		outline-offset: 2px;
	}
	li {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.35rem 0;
		border-top: 1px solid var(--line);
	}
	.dragged {
		opacity: 0.4;
	}
	.handle {
		display: grid;
		flex: none;
		margin-inline: -0.25rem;
		color: var(--ink-3);
		cursor: grab;
	}
	li .input {
		flex: 1 1 8rem;
		width: auto;
		min-width: 0;
	}
	li .count {
		flex: 0 0 3.6rem;
	}
	li .mode {
		flex: 0 0 8.5rem;
	}
	.icons .button {
		width: 1.9rem;
	}
	.icons > .button:last-child {
		margin-right: -0.35rem;
	}
	.foot {
		margin-top: 0.5rem;
	}
	.error {
		color: var(--critical);
		font-size: 0.87rem;
	}
	/* A finger cannot drag a row: it has the arrows. */
	@media (pointer: coarse) {
		.handle {
			display: none;
		}
		.icons .button {
			width: 2.4rem;
		}
	}
	@media (max-width: 30rem) {
		li {
			flex-wrap: wrap;
		}
		li .input:not(.count, .mode) {
			flex-basis: 60%;
		}
		li .mode {
			flex-grow: 1;
		}
	}
</style>
