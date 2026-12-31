<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Newer } from '#lib/api.ts';
	import { at, date } from '#lib/format.ts';
	import { session } from '#lib/session.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import { ask, failure, load, night, OUTCOMES, REASONS, STAGES, versions } from '#lib/versions.svelte.ts';
	import Dialog from './Dialog.svelte';
	import Icon from './Icon.svelte';
	import ReleaseNotes from './ReleaseNotes.svelte';

	const GUIDE = 'https://github.com/fadrcast/fadrcast-app/blob/main/docs/mises-a-jour.md';

	const now = $derived(versions.now);
	const last = $derived(now?.newer[0]);
	/** What has to be read, in the versions in between too. */
	const warnings = $derived((now?.newer ?? []).filter((release) => release.needs_someone));
	/** In the way to the version chosen: the later ones do not matter. */
	const toRead = $derived.by(() => {
		const newer = now?.newer ?? [];
		const from = newer.findIndex((release) => release.version === chosen?.version);
		return from < 0 ? [] : newer.slice(from).filter((release) => release.needs_someone);
	});
	/** The latest that asks for nothing, when the last one does. */
	const harmless = $derived(
		now?.newer[(now?.newer ?? []).findLastIndex((release) => release.needs_someone) + 1]
	);
	const failed = $derived(now && failure(now));

	let busy = $state(false);
	let chosen = $state<Newer>();
	let confirmed = $state(false);

	attempt(load);

	async function act(action: () => Promise<unknown>, done?: string) {
		busy = true;
		const worked = await attempt(action, done);
		busy = false;
		return worked;
	}

	async function install() {
		const version = chosen!.version;
		if (await act(() => ask('POST', '', { version, confirmed }))) chosen = undefined;
	}

	/** The server stops for a moment: no answer is not a failure. The page of the new version replaces this one. */
	$effect(() => {
		if (!now?.under_way) return;
		const timer = setTimeout(async () => {
			const answer = await load().catch(() => undefined);
			if (answer && answer.installed !== session.version) location.reload();
			else if (!answer && versions.now) versions.now = { ...versions.now };
		}, 2000);
		return () => clearTimeout(timer);
	});
</script>

{#if now}
	<section class="card">
		<div class="page-head">
			<div>
				<h2>Mises à jour</h2>
				<p class="muted">
					Version installée : {now.installed}.
					{#if now.trouble === 'off'}
						La recherche de nouvelles versions est désactivée sur ce serveur (<code>UPDATE_FEED</code>).
					{:else if now.trouble === 'not_published'}
						Aucune version n’est encore publiée.
					{:else if now.trouble}
						La liste des versions est injoignable pour le moment.
					{:else if now.checked_at}
						{last ? '' : 'C’est la dernière.'} Vérifié à {at(now.checked_at, now.timezone)}.
					{/if}
				</p>
			</div>
			<button
				class="button"
				disabled={busy || !!now.under_way || now.trouble === 'off'}
				onclick={() => act(() => ask('POST', '/check'))}
			>
				<Icon name="refresh" /> Vérifier maintenant
			</button>
		</div>

		<div class="parts">
			{#if now.under_way}
				<div class="under-way" role="status">
					<p>
						<strong>Installation de la version {now.under_way.version}</strong>
						<span class="muted">
							{now.under_way.stage ? STAGES[now.under_way.stage] : 'En attente du service de mise à jour'}…
						</span>
					</p>
					<progress aria-label="Mise à jour en cours"></progress>
					<p class="muted">
						L’interface s’arrête une minute environ, puis revient toute seule. Tu peux fermer cette page.
					</p>
				</div>
			{:else}
				{#if failed}
					<div>
						<p class="bad">
							La mise à jour {failed.to_version} a échoué.
							{failed.reason ? REASONS[failed.reason] : ''}
							{#if failed.outcome === 'rolled_back'}
								La version {failed.from_version} et sa base ont été remises en place.
							{/if}
						</p>
						{#if failed.detail}
							<details>
								<summary>Détail technique</summary>
								<pre>{failed.detail}</pre>
							</details>
						{/if}
					</div>
				{/if}
				{#if last}
					{#each now.newer as release (release.version)}<ReleaseNotes {release} />{/each}
					{#if now.ready}
						<div class="row">
							<button
								class="button button--primary"
								disabled={busy}
								onclick={() => ((chosen = last), (confirmed = false))}
							>
								<Icon name="download" /> Installer la version {last.version}
							</button>
							{#if harmless && harmless !== last}
								<button class="button" disabled={busy} onclick={() => (chosen = harmless)}>
									<Icon name="download" /> Installer seulement la {harmless.version}
								</button>
							{/if}
						</div>
					{/if}
				{/if}
			{/if}

			{#if now.ready}
				<div>
					<label class="check">
						<input
							type="checkbox"
							checked={now.auto_update}
							disabled={busy}
							onchange={(event) =>
								act(
									() => ask('PATCH', '', { auto_update: event.currentTarget.checked }),
									'Réglage enregistré.'
								)}
						/>
						<span>
							Installer les mises à jour automatiquement
							<small class="muted">
								La nuit, entre minuit et 6 h, à l’heure où il y a le moins d’auditeurs. Tu es prévenu au moins
								12 heures avant, puis du résultat. Une version qui demande une action de ta part attend
								toujours ton accord.
							</small>
						</span>
					</label>
					{#if now.auto_update}
						<div class="plan">
							{#if now.planned}
								<div class="row">
									<p>
										La version {now.planned.version} sera installée
										<strong>{night(now.planned.at, now.timezone)}</strong>.
									</p>
									<button class="button" disabled={busy} onclick={() => act(() => ask('POST', '/postpone'))}>
										<Icon name="calendar_clock" /> Repousser d’une nuit
									</button>
								</div>
							{:else if now.gave_up}
								<p>
									L’installation automatique a échoué : elle ne sera pas retentée pour cette version. Tu peux
									la lancer toi-même.
								</p>
							{:else if warnings.length}
								<p>La version {warnings.at(-1)?.version} attend ton accord : lis ce qu’elle demande.</p>
							{/if}
							<p class="muted">
								{#if now.mail && now.webhook}
									Tu es prévenu ici, par e-mail et par le webhook d’alerte.
								{:else if now.mail}
									Les administrateurs sont prévenus ici et par e-mail.
								{:else if now.webhook}
									Tu es prévenu ici et par le webhook d’alerte.
								{:else}
									Tu n’es prévenu qu’ici : ce serveur n’a ni envoi d’e-mails (<code>SMTP_HOST</code>) ni
									webhook d’alerte (<code>ALERT_WEBHOOK_URL</code>).
								{/if}
							</p>
						</div>
					{/if}
				</div>
			{:else}
				<div>
					<p>
						Ce serveur ne peut pas se mettre à jour depuis cette page : son service de mise à jour ne tourne
						pas. <a href={GUIDE}>Mettre à jour à la main</a>
					</p>
					{#if now.problem}
						<details>
							<summary>Détail technique</summary>
							<pre>{now.problem}</pre>
						</details>
					{/if}
				</div>
			{/if}

			{#if now.history.length}
				<div class="table-wrap">
					<table class="table">
						<thead>
							<tr><th>Version</th><th>Date</th><th class="wide">Lancée</th><th>Résultat</th></tr>
						</thead>
						<tbody>
							{#each now.history as update (update.id)}
								<tr>
									<td>{update.to_version}</td>
									<td>
										<span class="whole">{date(update.requested_at, now.timezone)},</span>
										{at(update.requested_at, now.timezone)}
									</td>
									<td class="wide">{update.automatic ? 'Automatiquement' : 'À la main'}</td>
									<td>{update.outcome ? OUTCOMES[update.outcome] : ''}</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			{/if}
		</div>
	</section>

	{#if chosen}
		<Dialog title="Installer la version {chosen.version} ?" onclose={() => (chosen = undefined)}>
			<div class="text">
				{#if now.live}
					<p class="bad">Un direct est à l’antenne : la mise à jour le couperait.</p>
				{/if}
				<p>
					Les auditeurs restent connectés. Pendant une minute environ, ils entendent le son de secours et
					cette interface ne répond pas.
				</p>
				<p>
					La base est sauvegardée avant. Si la nouvelle version ne marche pas, l’actuelle revient toute seule.
				</p>
				{#each toRead as release (release.version)}<ReleaseNotes {release} />{/each}
				{#if toRead.length}
					<label class="check">
						<input type="checkbox" bind:checked={confirmed} />
						J’ai lu ces notes et fait ce qu’elles demandent
					</label>
				{/if}
			</div>
			<div class="row end">
				<button class="button" onclick={() => (chosen = undefined)}><Icon name="close" /> Annuler</button>
				<button
					class="button button--primary"
					disabled={busy || (toRead.length > 0 && !confirmed)}
					onclick={install}
				>
					<Icon name="download" /> Installer maintenant
				</button>
			</div>
		</Dialog>
	{/if}
{/if}

<style>
	.parts {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 1.5rem;
		margin-top: 1.2rem;
	}
	.check span,
	.under-way {
		max-width: 44rem;
	}
	.plan {
		display: grid;
		gap: 0.6rem;
		margin-top: 0.8rem;
		/* Under the words of the box, not under the box. */
		padding-left: 1.55rem;
	}
	.plan p {
		max-width: 44rem;
	}
	.bad {
		color: var(--critical);
	}
	progress {
		width: 100%;
		margin-block: 0.5rem;
	}
	details {
		margin-top: 0.4rem;
	}
	summary {
		cursor: pointer;
	}
	pre {
		max-width: 100%;
		margin: 0.4rem 0 0;
		padding: 0.7rem;
		border-radius: var(--radius);
		background: var(--sunken);
		font-size: 0.8rem;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.text {
		display: grid;
		gap: 0.8rem;
		margin-bottom: 0.9rem;
	}
	.end {
		justify-content: flex-end;
		margin-top: 1.2rem;
	}
	.whole {
		white-space: nowrap;
	}
	/* Who started it is the least useful column. */
	@media (max-width: 40rem) {
		.wide {
			display: none;
		}
	}
</style>
