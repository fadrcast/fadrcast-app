<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { ApiError } from '#lib/client.ts';

	type State = { errors: Record<string, string>; busy: boolean };
	let {
		submit,
		label,
		children,
		extra
	}: {
		/** Sends the form. What it throws is shown next to the fields. */
		submit: () => Promise<unknown>;
		label: string;
		children: Snippet<[State]>;
		extra?: Snippet;
	} = $props();

	let errors = $state<Record<string, string>>({});
	let general = $state('');
	let busy = $state(false);

	async function onsubmit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		errors = {};
		general = '';
		try {
			await submit();
		} catch (error) {
			errors = error instanceof ApiError ? error.fields : {};
			general = error instanceof Error ? error.message : String(error);
		} finally {
			busy = false;
		}
	}
</script>

<form {onsubmit} novalidate>
	{@render children({ errors, busy })}
	{#if general && !Object.keys(errors).length}<p class="general" role="alert">{general}</p>{/if}
	<div class="row">
		<button class="button button--primary" disabled={busy}>{busy ? 'Un instant…' : label}</button>
		{@render extra?.()}
	</div>
</form>

<style>
	form {
		display: grid;
		gap: 0.9rem;
	}
	.general {
		color: var(--critical);
	}
</style>
