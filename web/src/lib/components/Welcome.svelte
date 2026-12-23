<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { session } from '#lib/session.svelte.ts';
	import Front from './Front.svelte';
	import NewAccount from './NewAccount.svelte';
	import SignIn from './SignIn.svelte';
</script>

{#if session.setup}
	<Front title="Bienvenue dans Fadrcast">
		<p class="muted">Crée le compte administrateur. Le code se trouve dans le journal du serveur.</p>
		<NewAccount path="/setup" code />
	</Front>
{:else}
	<Front title="Connexion"><SignIn /></Front>
{/if}
