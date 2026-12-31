<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Release } from '#lib/api.ts';
	import { get } from '#lib/client.ts';
	import ReleaseNotes from '#lib/components/ReleaseNotes.svelte';
	import { session } from '#lib/session.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let releases = $state<Release[]>([]);
	attempt(async () => (releases = await get<Release[]>('/changelog')));
</script>

<svelte:head><title>Nouveautés · Fadrcast</title></svelte:head>

<div class="page">
	<div class="page-head">
		<div>
			<h1>Nouveautés</h1>
			<p class="muted">Ce serveur utilise la version {session.version}.</p>
		</div>
	</div>
	{#each releases as release (release.version)}
		<ReleaseNotes {release} />
	{/each}
</div>
