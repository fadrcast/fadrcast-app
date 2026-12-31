<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { Invited } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Form from '#lib/components/Form.svelte';
	import Front from '#lib/components/Front.svelte';
	import NewAccount from '#lib/components/NewAccount.svelte';
	import SignIn from '#lib/components/SignIn.svelte';
	import { ROLE_HINTS, ROLES, session } from '#lib/session.svelte.ts';
	import { reload } from '#lib/station.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';

	// After the `#`: browsers do not send it, so no log of a server keeps it.
	const path = $derived(`/invitations/${encodeURIComponent(page.url.hash.slice(1))}`);
	let invited = $state<Invited>();
	let refused = $state('');
	let known = $state(false);
	/** Created from the link: the account is in the team already. */
	let created = $state(false);

	$effect(() => {
		get<Invited>(path).then(
			(answer) => (invited = answer),
			(error) => (refused = error.message)
		);
	});
	$effect(() => {
		if (created && session.user) goto('/', { replaceState: true });
	});

	async function join() {
		await call('POST', path);
		await reload();
		toast(`Tu fais maintenant partie de l’équipe « ${invited!.team} ».`);
		await goto('/teams', { replaceState: true });
	}
</script>

{#if refused}
	<Front title="Invitation">
		<p>{refused}</p>
		<p><a href="/">Aller à l’accueil</a></p>
	</Front>
{:else if invited}
	<Front title="Rejoindre « {invited.team} »">
		<p>Rôle proposé : <strong>{ROLES[invited.role]}</strong>. {ROLE_HINTS[invited.role]}</p>
		{#if session.user && !created}
			<Form submit={join} label="Rejoindre l’équipe" icon="group_add">
				{#snippet children()}
					<p class="muted">Tu es connecté avec {session.user?.email}.</p>
				{/snippet}
			</Form>
		{:else if known || !invited.registers}
			<SignIn />
			{#if invited.registers}
				<button class="button button--quiet" onclick={() => (known = false)}>
					<Icon name="person_add" /> Je n’ai pas de compte
				</button>
			{:else}
				<p class="muted">Pas encore de compte ? Demande à l’administrateur du serveur de t’en créer un.</p>
			{/if}
		{:else}
			<NewAccount path="{path}/account" email={invited.email ?? ''} oncreated={() => (created = true)} />
			<button class="button button--quiet" onclick={() => (known = true)}>
				<Icon name="login" /> J’ai déjà un compte
			</button>
		{/if}
	</Front>
{/if}
