<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- A page for someone who is not in the application yet. -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	let { title, children }: { title: string; children: Snippet } = $props();
</script>

<svelte:head><title>{title} · Fadrcast</title></svelte:head>

<main>
	<p translate="no">Fadrcast</p>
	<div class="card">
		<h1>{title}</h1>
		{@render children()}
	</div>
</main>

<style>
	main {
		display: grid;
		gap: 1.4rem;
		align-content: center;
		justify-content: center;
		grid-template-columns: min(26rem, 100%);
		min-height: 100dvh;
		padding: 1rem;
		background: var(--air);
	}
	p {
		color: var(--air-ink);
		font-size: 2.4rem;
		font-weight: 800;
		font-stretch: 118%;
		line-height: 1;
		letter-spacing: -0.03em;
	}
	.card {
		display: grid;
		gap: 0.9rem;
		padding: 1.8rem;
		border-radius: var(--radius);
		background: var(--page);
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
