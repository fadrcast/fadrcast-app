<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { session } from '#lib/session.svelte.ts';
	import AskEmail from './AskEmail.svelte';
	import Front from './Front.svelte';
	import NewAccount from './NewAccount.svelte';
	import SignIn from './SignIn.svelte';

	let step = $state<'login' | 'account' | 'password'>('login');
</script>

{#if session.setup}
	<Front title="Bienvenue dans Fadrcast">
		<p class="muted">Crée le compte administrateur. Le code se trouve dans le journal du serveur.</p>
		<NewAccount path="/setup" code />
	</Front>
{:else if step === 'account'}
	<Front title="Créer un compte">
		<AskEmail path="/registrations" label="Recevoir le lien" />
		{@render back()}
	</Front>
{:else if step === 'password'}
	<Front title="Mot de passe oublié">
		<AskEmail path="/password/forgotten" label="Recevoir un lien" />
		{@render back()}
	</Front>
{:else}
	<Front title="Connexion">
		<SignIn />
		{#if session.mail}
			<div class="row">
				<button class="button button--quiet" onclick={() => (step = 'password')}>
					<Icon name="key" /> Mot de passe oublié
				</button>
				{#if session.registration === 'open'}
					<button class="button button--quiet" onclick={() => (step = 'account')}>
						<Icon name="person_add" /> Créer un compte
					</button>
				{/if}
			</div>
		{/if}
	</Front>
{/if}

{#snippet back()}
	<div class="row">
		<button class="button button--quiet" onclick={() => (step = 'login')}>
			<Icon name="arrow_back" /> Revenir à la connexion
		</button>
	</div>
{/snippet}
