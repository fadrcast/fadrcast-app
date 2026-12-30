<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import X from '@lucide/svelte/icons/x';
	import type { Track } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { hour, minutes } from '#lib/format.ts';
	import { own } from '#lib/station.svelte.ts';
	import Days from './Days.svelte';
	import Dialog from './Dialog.svelte';
	import Field from './Field.svelte';
	import Form from './Form.svelte';

	let { track, onclose, onsaved }: { track: Track; onclose: () => void; onsaved: (track: Track) => void } =
		$props();

	/** A podcast only has a first and a last day. */
	const dates = $derived(track.category === 'podcast');
	const empty = () => ({
		starts_on: '',
		ends_on: '',
		days: [] as number[],
		hours: [] as { starts: string; ends: string }[]
	});
	// svelte-ignore state_referenced_locally
	let periods = $state(
		track.periods.length
			? track.periods.map((period) => ({
					starts_on: period.starts_on ?? '',
					ends_on: period.ends_on ?? '',
					days: [...period.days],
					hours: period.hours.map(({ starts_at, ends_at }) => ({
						starts: hour(starts_at),
						ends: hour(ends_at % 1440)
					}))
				}))
			: [empty()]
	);

	async function save() {
		const body = periods
			.map(({ starts_on, ends_on, days, hours }) => ({
				starts_on: starts_on || null,
				ends_on: ends_on || null,
				days: [...days].sort(),
				hours: hours.map(({ starts, ends }) => ({ starts_at: minutes(starts), ends_at: minutes(ends) }))
			}))
			// A period without any limit is the same as none.
			.filter((period) => period.starts_on || period.ends_on || period.days.length || period.hours.length);
		onsaved(await call<Track>('PUT', own(`/tracks/${track.id}/periods`), { periods: body }));
	}
</script>

<Dialog title="{dates ? 'Dates' : 'Périodes'} de « {track.title} »" {onclose}>
	<p class="muted">
		{#if dates}
			Le fichier passe à l’antenne du premier au dernier jour compris. En dehors, il reste dans la
			bibliothèque. Ce qui reste vide ne limite rien.
		{:else}
			La publicité peut commencer pendant l’une de ces périodes, à l’heure de la radio. Ce qui reste vide ne
			limite rien.
		{/if}
	</p>
	<Form submit={save} label="Enregistrer">
		{#snippet children({ errors })}
			{#if dates}
				<div class="two">
					<Field label="À partir du" type="date" bind:value={periods[0]!.starts_on} />
					<Field label="Jusqu’au" type="date" bind:value={periods[0]!.ends_on} />
				</div>
			{:else}
				{#each periods as period, index (period)}
					<section>
						<div class="two">
							<Field label="À partir du" type="date" bind:value={period.starts_on} />
							<Field label="Jusqu’au" type="date" bind:value={period.ends_on} />
						</div>
						<Days label={period.days.length ? 'Jours' : 'Jours (tous)'} bind:value={period.days} />
						<fieldset>
							<legend>{period.hours.length ? 'Heures' : 'Heures (toute la journée)'}</legend>
							{#each period.hours as range, place (range)}
								<div class="row">
									<input class="input" type="time" aria-label="De" bind:value={range.starts} required />
									<span>à</span>
									<input class="input" type="time" aria-label="À" bind:value={range.ends} required />
									<button
										class="button button--quiet button--icon"
										type="button"
										aria-label="Retirer cette plage"
										title="Retirer cette plage"
										onclick={() => period.hours.splice(place, 1)}
									>
										<X aria-hidden="true" />
									</button>
									{#if minutes(range.ends) <= minutes(range.starts)}<small class="muted">
											le lendemain
										</small>{/if}
								</div>
							{/each}
							<button
								class="button"
								type="button"
								onclick={() => period.hours.push({ starts: '07:00', ends: '09:00' })}
							>
								<Plus aria-hidden="true" /> Ajouter une plage horaire
							</button>
						</fieldset>
						{#if periods.length > 1}
							<button class="button button--danger" type="button" onclick={() => periods.splice(index, 1)}>
								Supprimer cette période
							</button>
						{/if}
					</section>
				{/each}
				<div class="row">
					<button class="button" type="button" onclick={() => periods.push(empty())}>
						<Plus aria-hidden="true" /> Ajouter une période
					</button>
				</div>
			{/if}
			{#if errors.periods}<p class="error" role="alert">{errors.periods}</p>{/if}
		{/snippet}
	</Form>
</Dialog>

<style>
	p {
		margin-bottom: 0.9rem;
	}
	section {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.8rem;
		padding: 0.9rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		justify-items: start;
	}
	.two {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(10.5rem, 100%), 1fr));
		gap: 0.8rem;
		width: 100%;
	}
	fieldset {
		display: grid;
		gap: 0.4rem;
		justify-items: start;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 0.3rem;
		padding: 0;
		font-weight: 600;
		font-size: 0.9rem;
	}
	.row .input {
		width: auto;
	}
	.error {
		color: var(--critical);
	}
</style>
