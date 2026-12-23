<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<!-- Where the links of e-mails lead. -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { Link, Session } from '#lib/api.ts';
	import { call, get } from '#lib/client.ts';
	import Field from '#lib/components/Field.svelte';
	import Form from '#lib/components/Form.svelte';
	import Front from '#lib/components/Front.svelte';
	import NewAccount from '#lib/components/NewAccount.svelte';
	import { signedIn } from '#lib/session.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';

	const path = $derived(`/links/${encodeURIComponent(page.url.hash.slice(1))}`);
	let link = $state<Link>();
	let refused = $state('');
	let password = $state('');

	$effect(() => {
		get<Link>(path).then(
			(answer) => (link = answer),
			(error) => (refused = error.message)
		);
	});

	const enter = () => goto('/', { replaceState: true });

	async function choose() {
		signedIn(await call<Session>('POST', `${path}/password`, { password }));
		toast('Mot de passe modifié.');
		await enter();
	}
</script>

{#if refused}
	<Front title="Lien périmé">
		<p>{refused}</p>
		<p><a href="/">Aller à l’accueil</a></p>
	</Front>
{:else if link?.purpose === 'account'}
	<Front title="Créer un compte">
		<NewAccount path="{path}/account" email={link.email} checked oncreated={enter} />
	</Front>
{:else if link}
	<Front title="Nouveau mot de passe">
		<p class="muted">Pour le compte {link.email}. Les autres appareils seront déconnectés.</p>
		<Form submit={choose} label="Enregistrer">
			{#snippet children({ errors })}
				<Field
					label="Nouveau mot de passe"
					type="password"
					autocomplete="new-password"
					bind:value={password}
					error={errors.password}
					hint="10 caractères au moins."
				/>
			{/snippet}
		</Form>
	</Front>
{/if}
