<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { current, remember } from '#lib/station.svelte.ts';

	let { children } = $props();
	const id = $derived(current.station?.id);
	$effect(() => {
		if (id) remember(id);
	});
</script>

{#if id}
	<!-- Everything on a page belongs to its station. -->
	{#key id}{@render children()}{/key}
{:else}
	<div class="empty">
		<h1>Cette station n’existe pas</h1>
		<p>Elle a été supprimée, ou tu ne fais pas partie de son équipe. <a href="/">Revenir à l’accueil</a></p>
	</div>
{/if}
