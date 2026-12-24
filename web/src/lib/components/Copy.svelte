<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import CopyIcon from '@lucide/svelte/icons/copy';
	import { toast } from '#lib/toast.svelte.ts';
	let { label, value }: { label: string; value: string } = $props();
	let input = $state<HTMLInputElement>();

	async function copy() {
		input?.select();
		try {
			await navigator.clipboard.writeText(value);
			toast('Copié.');
		} catch {
			// Browsers only allow it over HTTPS: the text is selected at least.
			toast('Sélectionné : copie-le avec le clavier.');
		}
	}
</script>

<div class="field">
	<span>{label}</span>
	<div class="line">
		<input class="input" readonly {value} aria-label={label} bind:this={input} />
		<button class="button" type="button" onclick={copy}><CopyIcon aria-hidden="true" /> Copier</button>
	</div>
</div>

<style>
	.line {
		display: flex;
		gap: 0.5rem;
	}
	.input {
		background: var(--sunken);
	}
</style>
