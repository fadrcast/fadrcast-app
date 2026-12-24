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
	/* The only button of the page is as wide as its fields. */
	.card :global(.foot > .button) {
		flex: 1;
	}
	/* The words, not the invisible edge of the buttons, are level with the fields. */
	.card > :global(.button--quiet) {
		justify-self: start;
	}
	.card > :global(:is(.row, .button--quiet)) {
		margin: -0.4rem 0 -0.4rem calc(-0.55rem - 1px);
	}
	.card > :global(.row) {
		gap: 0;
	}
</style>
