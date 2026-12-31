<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { Geo } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Form from '#lib/components/Form.svelte';
	import { countries, countryName } from '#lib/countries.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt, toast } from '#lib/toast.svelte.ts';

	let geo = $state<Geo>();
	let typed = $state('');
	let busy = $state(false);
	let picker = $state<HTMLInputElement>();
	/** As saved: the message cannot go while it is needed. */
	let restricted = $state(false);

	const keep = (saved: Geo) => {
		geo = saved;
		restricted = saved.mode !== 'off';
	};
	attempt(async () => keep(await get<Geo>(own('/geo'))));

	const chosen = $derived(
		(geo?.countries ?? [])
			.map((code) => ({ code, name: countryName(code) }))
			.sort((a, b) => a.name.localeCompare(b.name, 'fr'))
	);

	/** Once the whole name of a country is there, typed or picked. */
	function add() {
		const name = typed.trim().toLocaleLowerCase('fr');
		const found = countries.find((country) => country.name.toLocaleLowerCase('fr') === name);
		if (!found) return;
		if (!geo!.countries.includes(found.code)) geo!.countries.push(found.code);
		typed = '';
	}

	async function save() {
		const { mode, countries } = geo!;
		keep(await call<Geo>('PUT', own('/geo'), { mode, countries }));
		toast(
			mode === 'off'
				? 'Tous les pays peuvent écouter.'
				: 'Réglage enregistré. Les auditeurs concernés déjà connectés sont coupés.'
		);
	}

	/** Only the message changes: what is being edited stays. */
	async function send(method: 'POST' | 'DELETE', body?: FormData) {
		busy = true;
		await attempt(async () => {
			geo!.message = (await call<Geo>(method, own('/geo/message'), body)).message;
		});
		busy = false;
		if (picker) picker.value = '';
	}

	function upload(files: FileList | null) {
		if (!files?.[0]) return;
		const body = new FormData();
		body.append('message', files[0]);
		return send('POST', body);
	}
</script>

{#if geo}
	<section class="card">
		<h2>Pays</h2>
		{#if geo.unreadable}
			<p class="error" role="status">
				La base de pays de ce serveur est introuvable ou illisible. En attendant, tous les pays peuvent
				écouter{geo.mode === 'off' ? '' : ', même ceux que tu as bloqués'}. Vérifie le fichier indiqué par
				<code>GEOIP_DATABASE</code>, puis redémarre Fadrcast.
			</p>
		{:else if !geo.available}
			<p class="muted">
				Tous les pays peuvent écouter. Pour en bloquer, ce serveur a besoin d’une base de pays : voir la
				variable
				<code>GEOIP_DATABASE</code> dans la documentation.
			</p>
		{:else}
			<Form submit={save} label="Enregistrer">
				{#snippet children({ errors })}
					{#if geo}
						<fieldset>
							<legend>Qui peut écouter</legend>
							<label class="check">
								<input type="radio" bind:group={geo.mode} value="off" />
								<span>Tous les pays</span>
							</label>
							<label class="check">
								<input type="radio" bind:group={geo.mode} value="block" />
								<span>Tous les pays, sauf ceux de la liste</span>
							</label>
							<label class="check">
								<input type="radio" bind:group={geo.mode} value="allow" />
								<span>Seulement les pays de la liste</span>
							</label>
						</fieldset>
						{#if errors.mode}<p class="error" role="alert">{errors.mode}</p>{/if}

						{#if geo.mode !== 'off'}
							<label class="field narrow">
								<span>Ajouter un pays</span>
								<input
									class="input"
									list="countries"
									autocomplete="off"
									placeholder="Commence à taper son nom"
									bind:value={typed}
									oninput={add}
									onkeydown={(event) => event.key === 'Enter' && event.preventDefault()}
									aria-invalid={!!errors.countries}
								/>
								{#if errors.countries}<span class="error" role="alert">{errors.countries}</span>{/if}
							</label>
							<datalist id="countries">
								{#each countries as country (country.code)}<option value={country.name}></option>{/each}
							</datalist>
							{#if chosen.length}
								<ul class="chosen">
									{#each chosen as { code, name } (code)}
										<li>
											{name}
											<button
												type="button"
												aria-label="Retirer {name}"
												title="Retirer"
												onclick={() => (geo!.countries = geo!.countries.filter((other) => other !== code))}
											>
												<Icon name="close" />
											</button>
										</li>
									{/each}
								</ul>
							{/if}
						{/if}

						<div>
							<h3>Message pour les auditeurs bloqués</h3>
							<p class="muted">
								Un fichier MP3, joué à la place de la radio. Il est nécessaire pour bloquer des pays.
								{geo.message ? 'Un message est enregistré.' : 'Aucun message pour l’instant.'}
							</p>
							<div class="row">
								<button class="button" type="button" disabled={busy} onclick={() => picker?.click()}>
									<Icon name="upload_file" />
									{busy ? 'Un instant…' : geo.message ? 'Remplacer le message' : 'Choisir un MP3'}
								</button>
								{#if geo.message && !restricted}
									<button class="button" type="button" disabled={busy} onclick={() => send('DELETE')}>
										<Icon name="delete" /> Retirer
									</button>
								{/if}
							</div>
							<input
								bind:this={picker}
								type="file"
								accept="audio/mpeg,.mp3"
								aria-label="Message"
								hidden
								onchange={(event) => upload(event.currentTarget.files)}
							/>
						</div>

						<p class="muted note">
							Le pays vient de l’adresse IP : un VPN le contourne, et un auditeur dont le pays est inconnu
							peut écouter.
							{#if geo.source?.startsWith('DBIP')}
								<a href="https://db-ip.com" rel="noreferrer">IP Geolocation by DB-IP</a>
							{/if}
						</p>
					{/if}
				{/snippet}
			</Form>
		{/if}
	</section>
{/if}

<style>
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
		font-weight: 600;
		font-size: 0.9rem;
	}
	h3 {
		margin: 0 0 0.2rem;
		font-size: 0.9rem;
		font-weight: 600;
	}
	h3 + p {
		margin-bottom: 0.6rem;
		font-size: 0.87rem;
	}
	.error {
		color: var(--critical);
		font-size: 0.87rem;
	}
	.chosen {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.chosen li {
		display: flex;
		align-items: center;
		gap: 0.15rem;
		padding-left: 0.75rem;
		border-radius: var(--radius);
		background: var(--sunken);
		font-size: 0.9rem;
	}
	.chosen button {
		display: grid;
		place-items: center;
		width: var(--control);
		height: var(--control);
		padding: 0;
		border: 0;
		border-radius: var(--radius);
		background: none;
		color: var(--ink-2);
		cursor: pointer;
	}
	.chosen button:hover {
		color: var(--ink);
	}
	.note {
		font-size: 0.87rem;
	}
</style>
