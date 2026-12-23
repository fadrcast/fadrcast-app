<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import Dialog from './Dialog.svelte';

	let {
		title,
		label,
		expected,
		onconfirm,
		onclose,
		children
	}: {
		title: string;
		label: string;
		/** To type before a deletion that cannot be undone. */
		expected?: string;
		onconfirm: () => Promise<unknown>;
		onclose: () => void;
		children: Snippet;
	} = $props();
	let typed = $state('');
	let busy = $state(false);

	async function confirm() {
		busy = true;
		await onconfirm();
		busy = false;
	}
</script>

<Dialog {title} {onclose}>
	<div class="text">{@render children()}</div>
	{#if expected}
		<label class="field">
			<span>Pour confirmer, tape « {expected} »</span>
			<input class="input" autocomplete="off" bind:value={typed} />
		</label>
	{/if}
	<div class="row end">
		<button class="button" onclick={onclose}>Annuler</button>
		<button
			class="button button--primary"
			disabled={busy || (!!expected && typed.trim() !== expected.trim())}
			onclick={confirm}
		>
			{label}
		</button>
	</div>
</Dialog>

<style>
	.text {
		display: grid;
		gap: 0.6rem;
		margin-bottom: 0.9rem;
	}
	.end {
		justify-content: flex-end;
		margin-top: 1.2rem;
	}
</style>
