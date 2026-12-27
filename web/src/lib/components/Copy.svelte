<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import CopyIcon from '@lucide/svelte/icons/copy';
	import Open from '@lucide/svelte/icons/external-link';
	import { toast } from '#lib/toast.svelte.ts';
	/** `open`: this address can be read in a browser. */
	let {
		label,
		value,
		hint,
		open = false
	}: { label: string; value: string; hint?: string; open?: boolean } = $props();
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
		{#if open}
			<a
				class="button button--icon"
				href={value}
				target="_blank"
				rel="noopener"
				aria-label="Ouvrir : {label}"
				title="Ouvrir dans un nouvel onglet"
			>
				<Open aria-hidden="true" />
			</a>
		{/if}
	</div>
	{#if hint}<small>{hint}</small>{/if}
</div>

<style>
	.line {
		display: flex;
		gap: 0.5rem;
	}
	.input {
		background: var(--sunken);
	}
	.button {
		flex: none;
	}
	/* The address takes the whole width: cut short, it says nothing. */
	@media (max-width: 30rem) {
		.line {
			flex-wrap: wrap;
		}
	}
</style>
