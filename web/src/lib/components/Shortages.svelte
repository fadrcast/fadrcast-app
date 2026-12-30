<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	/** What has too little music for the gaps of the station: see `shortages`. */
	let { list }: { list: string[] } = $props();
</script>

<!-- Always there: what appears in it is read aloud. -->
<div role="status">
	{#if list.length}
		<p>Pas assez de musique pour les écarts de rotation : ils seront raccourcis si besoin, sans silence.</p>
		<ul class="muted">
			{#each list as line, index (index)}<li>{line}</li>{/each}
		</ul>
	{/if}
</div>

<style>
	div:empty {
		display: none;
	}
	p {
		margin: 0;
		font-weight: 600;
	}
	ul {
		margin: 0.4rem 0 0;
		padding: 0;
		list-style: none;
	}
	li + li {
		margin-top: 0.2rem;
	}
</style>
