<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import Trash from '@lucide/svelte/icons/trash-2';
	import type { ApiKey, NewApiKey } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Confirm from '#lib/components/Confirm.svelte';
	import Copy from '#lib/components/Copy.svelte';
	import Dialog from '#lib/components/Dialog.svelte';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import { at } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	const address = `${location.origin}/mcp`;
	const rights = { read: 'Lecture', edit: 'Lecture et modification' };

	let keys = $state<ApiKey[]>([]);
	let adding = $state<{ name: string; access: ApiKey['access'] } | null>(null);
	/** Shown once: only its hash is kept. */
	let created = $state<NewApiKey | null>(null);
	let removing = $state<ApiKey | null>(null);

	const load = async () => (keys = await get<ApiKey[]>(own('/keys')));
	attempt(load);

	async function add() {
		created = await call<NewApiKey>('POST', own('/keys'), adding!);
		adding = null;
		await load();
	}

	const remove = () =>
		attempt(async () => {
			await call('DELETE', own(`/keys/${removing!.id}`));
			removing = null;
			await load();
		}, 'Clé supprimée.');
</script>

<section class="card">
	<div class="page-head">
		<div>
			<h2>Assistant IA</h2>
			<p class="muted">
				Un assistant compatible MCP, comme Claude Code, peut gérer la bibliothèque, les playlists et la
				programmation de cette station, et lire ses statistiques. Il ne supprime rien et ne met pas la station
				à l’antenne.
			</p>
		</div>
		<button class="button" onclick={() => (adding = { name: '', access: 'edit' })}>
			<Plus aria-hidden="true" /> Créer une clé
		</button>
	</div>
	<Copy label="Adresse du serveur MCP" value={address} />
	<div class="lines">
		{#each keys as key (key.id)}
			<div>
				<span class="grow">{key.name} <span class="tag">{rights[key.access]}</span></span>
				<span class="muted when">
					{key.last_used_at
						? `Dernier usage : ${at(key.last_used_at, live.now?.station.timezone ?? 'UTC', { day: 'numeric', month: 'short' })}`
						: 'Jamais utilisée'}
				</span>
				<span class="icons">
					<button
						class="button button--quiet button--danger button--icon"
						onclick={() => (removing = key)}
						aria-label="Supprimer {key.name}"
						title="Supprimer"
					>
						<Trash aria-hidden="true" />
					</button>
				</span>
			</div>
		{/each}
	</div>
</section>

{#if adding}
	<Dialog title="Créer une clé" onclose={() => (adding = null)}>
		<Form submit={add} label="Créer">
			{#snippet children({ errors })}
				{#if adding}
					<Field label="Nom" placeholder="Claude Code" bind:value={adding.name} error={errors.name} />
					<label class="field">
						<span>Droits</span>
						<select class="input" bind:value={adding.access}>
							<option value="edit">{rights.edit}</option>
							<option value="read">{rights.read}</option>
						</select>
					</label>
				{/if}
			{/snippet}
		</Form>
	</Dialog>
{:else if created}
	<Dialog title="Clé créée" onclose={() => (created = null)}>
		<div class="shown">
			<p>Copie-la maintenant : elle ne sera plus affichée.</p>
			<Copy label="Clé" value={created.secret} />
			<Copy
				label="Ajout dans Claude Code"
				value={`claude mcp add --transport http fadrcast ${address} --header "Authorization: Bearer ${created.secret}"`}
			/>
		</div>
	</Dialog>
{:else if removing}
	<Confirm
		title="Supprimer « {removing.name} » ?"
		label="Supprimer la clé"
		onconfirm={remove}
		onclose={() => (removing = null)}
	>
		<p>L’assistant qui l’utilise n’aura plus accès à la station.</p>
	</Confirm>
{/if}

<style>
	h2 {
		margin: 0;
	}
	section :global(.field) {
		margin-top: 0.8rem;
	}
	.lines {
		margin-top: 0.8rem;
	}
	.shown {
		display: grid;
		gap: 0.9rem;
	}
	.shown p {
		margin: 0;
	}
	.when {
		font-size: 0.87rem;
	}
</style>
