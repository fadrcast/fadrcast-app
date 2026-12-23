<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- A page for someone who is not in the application yet. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	let { title, children }: { title: string; children: Snippet } = $props();
</script>

<svelte:head><title>{title} · Fadrcast</title></svelte:head>

<main>
	<div class="card">
		<img src="/favicon.svg" alt="" width="44" height="44" />
		<h1>{title}</h1>
		{@render children()}
	</div>
</main>

<style>
	main {
		display: grid;
		place-items: center;
		min-height: 100dvh;
		padding: 1rem;
	}
	.card {
		display: grid;
		gap: 0.9rem;
		width: min(26rem, 100%);
		padding: 1.8rem;
	}
</style>
