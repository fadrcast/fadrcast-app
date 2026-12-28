<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';

	let { total, last, number = $bindable() }: { total: string; last: number; number: number } = $props();
</script>

<div class="pager">
	<span class="muted">{total}</span>
	{#if last > 1}
		<span class="page">Page {number.toLocaleString('fr-FR')} sur {last.toLocaleString('fr-FR')}</span>
		<button
			class="button button--icon"
			type="button"
			disabled={number <= 1}
			onclick={() => number--}
			aria-label="Page précédente"
			title="Page précédente"
		>
			<ChevronLeft aria-hidden="true" />
		</button>
		<button
			class="button button--icon"
			type="button"
			disabled={number >= last}
			onclick={() => number++}
			aria-label="Page suivante"
			title="Page suivante"
		>
			<ChevronRight aria-hidden="true" />
		</button>
	{/if}
</div>

<style>
	.pager {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: var(--control);
		margin-top: 0.8rem;
	}
	.muted {
		margin-right: auto;
	}
	.page {
		margin-right: 0.4rem;
		font-variant-numeric: tabular-nums;
	}
</style>
