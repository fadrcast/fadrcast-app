<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import type { Standby } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let standby = $state<Standby>();
	let busy = $state(false);
	let picker = $state<HTMLInputElement>();
	attempt(async () => (standby = await get<Standby>(own('/standby'))));

	async function send(method: 'POST' | 'DELETE', done: string, body?: FormData) {
		busy = true;
		await attempt(async () => {
			standby = await call<Standby>(method, own('/standby/sound'), body);
		}, done);
		busy = false;
		if (picker) picker.value = '';
	}

	function upload(files: FileList | null) {
		if (!files?.[0]) return;
		const body = new FormData();
		body.append('sound', files[0]);
		return send('POST', 'Son de secours enregistré.', body);
	}
</script>

{#if standby}
	<section class="card">
		<h2>Son de secours</h2>
		<p class="muted">
			Pendant une mise à jour ou une panne, les auditeurs restent connectés et entendent ce son en boucle,
			jusqu’au retour de la radio.
			{standby.sound ? 'Un son est enregistré.' : 'Sans fichier, ils n’entendent rien en attendant.'}
		</p>
		{#if standby.ready === false}
			<p class="error" role="status">
				Le service de secours ne tourne pas : pendant une coupure, les auditeurs seraient déconnectés. Voir
				« Exploiter la station » dans la documentation.
			</p>
		{/if}
		<div class="row">
			<button class="button" type="button" disabled={busy} onclick={() => picker?.click()}>
				<Icon name="upload_file" />
				{busy ? 'Un instant…' : standby.sound ? 'Remplacer le son' : 'Choisir un son'}
			</button>
			{#if standby.sound}
				<button
					class="button"
					type="button"
					disabled={busy}
					onclick={() => send('DELETE', 'Son de secours retiré.')}
				>
					<Icon name="delete" /> Retirer
				</button>
			{/if}
		</div>
		<p class="muted note">
			5 minutes au plus. Il est converti au format de la radio, au même volume que la musique.
		</p>
		<input
			bind:this={picker}
			type="file"
			accept="audio/*"
			aria-label="Son de secours"
			hidden
			onchange={(event) => upload(event.currentTarget.files)}
		/>
	</section>
{/if}

<style>
	.note {
		margin-top: 0.5rem;
		font-size: 0.87rem;
	}
	.error {
		margin-bottom: 0.7rem;
		color: var(--critical);
		font-size: 0.9rem;
	}
</style>
