<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { page } from '$app/state';
	import { own } from '#lib/station.svelte.ts';

	const tabs = $derived([
		{ href: own('/schedule'), name: 'Programmes' },
		{ href: own('/schedule/interruptions'), name: 'Interruptions' },
		{ href: own('/schedule/simulation'), name: 'Simulation' }
	]);
</script>

<nav class="tabs" aria-label="Planning">
	{#each tabs as { href, name } (href)}
		<a {href} aria-current={page.url.pathname === href ? 'page' : undefined}>{name}</a>
	{/each}
</nav>
