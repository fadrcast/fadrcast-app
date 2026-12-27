<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { InterruptionDetails, Outlook, StepMode, Summary } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { ALL_CATEGORIES, CATEGORIES, hour, minutes } from '#lib/format.ts';
	import { pageOf, warning } from '#lib/interruptions.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import Days from './Days.svelte';
	import Dialog from './Dialog.svelte';
	import Field from './Field.svelte';
	import Form from './Form.svelte';
	import TrackPicker from './TrackPicker.svelte';

	let {
		interruption,
		playlists,
		onclose,
		onsaved
	}: {
		/** Nothing: a new one. */
		interruption: InterruptionDetails | null;
		playlists: Summary[];
		onclose: () => void;
		onsaved: () => void;
	} = $props();

	// svelte-ignore state_referenced_locally
	const old = interruption;
	let form = $state({
		name: old?.name ?? '',
		active: old?.active ?? true,
		public: old?.public ?? true,
		days: [...(old?.days ?? [0, 1, 2, 3, 4, 5, 6])],
		starts: hour(old?.starts_at ?? 9 * 60),
		repeats: !!old?.every,
		every: old?.every ?? 60,
		until: hour(old?.until ?? 18 * 60),
		on_time: old?.on_time ?? true,
		source: old?.ads ? 'ads' : old?.playlist_id ? 'playlist' : 'track',
		track_id: old?.track_id ?? null,
		playlist_id: old?.playlist_id ?? null,
		/** The longest, in minutes. */
		longest: (old?.max_seconds ?? 120) / 60,
		count: old?.count ?? 1,
		mode: (old?.mode ?? 'shuffle') as StepMode,
		intro_id: old?.intro_id ?? null,
		outro_id: old?.outro_id ?? null,
		bed_id: old?.bed_id ?? null,
		bed_below: old?.bed_below ?? 18,
		bed_around: old?.bed_around ?? false
	});
	let outlook = $state<Outlook>();

	const groups = $derived(
		ALL_CATEGORIES.map((category) => ({
			name: CATEGORIES[category].name,
			playlists: playlists.filter((playlist) => playlist.category === category)
		})).filter((group) => group.playlists.length)
	);
	/** When, and what: enough to know whether there is something to play. */
	const draft = $derived({
		days: [...form.days].sort(),
		starts_at: minutes(form.starts),
		every: form.repeats ? form.every : null,
		until: form.repeats ? minutes(form.until) : null,
		track_id: form.source === 'track' ? form.track_id : null,
		playlist_id: form.source === 'playlist' ? form.playlist_id : null,
		ads: form.source === 'ads',
		max_seconds: form.source === 'ads' ? Math.round(form.longest * 60) : null
	});
	$effect(() => {
		const body = draft;
		outlook = undefined;
		if ((!body.track_id && !body.playlist_id && !body.ads) || !body.days.length) return;
		let current = true;
		const timer = setTimeout(() => {
			// A form half filled is not an error yet.
			call<Outlook>('POST', own('/interruptions/preview'), body)
				.then((answer) => current && (outlook = answer))
				.catch(() => {});
		}, 250);
		return () => {
			current = false;
			clearTimeout(timer);
		};
	});
	const alarm = $derived(outlook && warning(outlook, draft.ads));

	async function save() {
		const { name, active, on_time, count, mode, intro_id, outro_id, bed_id, bed_below, bed_around } = form;
		const body = {
			...draft,
			...{ name, active, public: form.public, on_time, count, mode },
			...{ intro_id, outro_id, bed_id, bed_below, bed_around }
		};
		await (old
			? call('PUT', own(`/interruptions/${old.id}`), body)
			: call('POST', own('/interruptions'), body));
		onsaved();
	}

	const remove = () =>
		attempt(async () => {
			await call('DELETE', own(`/interruptions/${old!.id}`));
			onsaved();
		}, 'Interruption supprimée.');
</script>

<Dialog title={old ? 'Modifier l’interruption' : 'Nouvelle interruption'} wide {onclose}>
	<Form submit={save} label="Enregistrer">
		{#snippet children({ errors })}
			<div class="columns">
				<div class="column">
					<Field label="Nom" placeholder="Flash de 9 h" bind:value={form.name} error={errors.name} />
					<Days bind:value={form.days} error={errors.days && 'Choisis au moins un jour.'} />
					<div class="pair">
						<Field label="Heure" type="time" bind:value={form.starts} error={errors.starts_at} />
						<label class="check">
							<input type="checkbox" bind:checked={form.repeats} /><span>Répéter</span>
						</label>
						{#if form.repeats}
							<Field
								label="Toutes les (min)"
								type="number"
								min="1"
								max="1440"
								bind:value={form.every}
								error={errors.every}
							/>
							<Field label="Jusqu’à" type="time" bind:value={form.until} error={errors.until} />
						{/if}
					</div>
					<fieldset>
						<legend>Départ</legend>
						<label class="check">
							<input type="radio" bind:group={form.on_time} value={true} />
							<span>
								À l’heure pile
								<small class="muted">Le titre en cours est coupé, et n’est pas repris.</small>
							</span>
						</label>
						<label class="check">
							<input type="radio" bind:group={form.on_time} value={false} />
							<span>À la fin du titre en cours</span>
						</label>
					</fieldset>
				</div>
				<div class="column">
					<label class="field">
						<span>À diffuser</span>
						<select class="input" bind:value={form.source}>
							<option value="track">Un fichier</option>
							<option value="playlist">Des fichiers d’une playlist</option>
							<option value="ads">Les publicités du moment</option>
						</select>
					</label>
					{#if form.source === 'track'}
						<TrackPicker
							label="Fichier"
							bind:value={form.track_id}
							title={old?.track_id ? old.source : null}
							error={errors.track_id}
						/>
					{:else if form.source === 'ads'}
						<Field
							label="Durée maximale des publicités (min)"
							type="number"
							min="0.5"
							max="60"
							step="0.5"
							bind:value={form.longest}
							error={errors.max_seconds}
							hint="L’intro et l’extro s’y ajoutent. La publicité la moins récemment diffusée passe d’abord."
						/>
						{#if outlook?.page}
							<p class="next">
								<strong>Au prochain passage</strong>
								<span>{pageOf(outlook.page)}</span>
								<small class="muted">Si rien ne change d’ici là.</small>
							</p>
						{/if}
						{#if outlook?.too_long.length}
							<p class="alarm">Trop longues pour cette durée : {outlook.too_long.join(', ')}.</p>
						{/if}
					{:else}
						<label class="field">
							<span>Playlist</span>
							<select class="input" bind:value={form.playlist_id}>
								{#each groups as group (group.name)}
									<optgroup label={group.name}>
										{#each group.playlists as { id, name } (id)}<option value={id}>{name}</option>{/each}
									</optgroup>
								{/each}
							</select>
							{#if errors.playlist_id ?? errors.track_id}
								<span class="error">{errors.playlist_id ?? 'Choisis une playlist.'}</span>
							{/if}
						</label>
						<div class="pair">
							<Field
								label="Nombre de fichiers"
								type="number"
								min="1"
								max="100"
								bind:value={form.count}
								error={errors.count}
							/>
							<label class="field">
								<span>Ordre</span>
								<select class="input" bind:value={form.mode}>
									<option value="shuffle">Au hasard</option>
									<option value="sequential">Dans l’ordre</option>
								</select>
							</label>
						</div>
					{/if}
					{#if alarm}<p class="alarm" role="status">{alarm}</p>{/if}
					<TrackPicker
						label="Intro (facultative)"
						optional
						bind:value={form.intro_id}
						title={old?.intro ?? null}
					/>
					<TrackPicker
						label="Extro (facultative)"
						optional
						bind:value={form.outro_id}
						title={old?.outro ?? null}
					/>
					<TrackPicker
						label="Fond sonore (facultatif)"
						optional
						bind:value={form.bed_id}
						title={old?.bed ?? null}
						error={errors.bed_id}
					/>
					{#if form.bed_id !== null}
						<Field
							label="Volume du fond (dB sous les voix)"
							type="number"
							min="6"
							max="40"
							bind:value={form.bed_below}
							error={errors.bed_below}
							hint="Plus le nombre est grand, plus le fond est discret. Il tourne en boucle jusqu’à la fin."
						/>
						{#if form.intro_id !== null || form.outro_id !== null}
							<label class="check">
								<input type="checkbox" bind:checked={form.bed_around} />
								<span>Aussi sous l’intro et l’extro</span>
							</label>
						{/if}
					{/if}
				</div>
				<label class="check">
					<input type="checkbox" bind:checked={form.active} />
					<span>Active <small class="muted">Décoche pour la mettre en pause.</small></span>
				</label>
				<label class="check">
					<input type="checkbox" bind:checked={form.public} />
					<span>
						Visible dans l’API publique
						<small class="muted">
							Décoche pour la retirer du planning donné aux sites. Elle passe quand même.
						</small>
					</span>
				</label>
			</div>
		{/snippet}
		{#snippet extra()}
			{#if old}
				<button class="button button--danger" type="button" onclick={remove}>Supprimer</button>
			{/if}
		{/snippet}
	</Form>
</Dialog>

<style>
	.columns {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.9rem 2rem;
	}
	.column {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		align-content: start;
		gap: 0.9rem;
	}
	/* When on the left, what on the right. */
	@media (min-width: 48rem) {
		.columns {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	fieldset {
		display: grid;
		gap: 0.4rem;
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
	.next {
		display: grid;
		padding: 0.6rem 0.8rem;
		border-radius: 8px;
		background: var(--sunken);
		overflow-wrap: anywhere;
	}
	.next small {
		color: var(--ink-2);
	}
	.pair {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		align-items: start;
		gap: 0.8rem;
	}
	/* Level with the fields, which have their names above them. */
	.pair .check {
		align-items: center;
		min-height: var(--control);
		margin-top: 1.6rem;
	}
	.pair .check input {
		margin: 0;
	}
	.alarm {
		padding: 0.6rem 0.8rem;
		border-radius: 8px;
		background: var(--critical-wash);
		color: var(--critical);
	}
	.error {
		color: var(--critical);
		font-size: 0.87rem;
	}
</style>
