<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();

	function open(dialog: HTMLDialogElement) {
		dialog.showModal();
	}
</script>

<dialog {@attach open} {onclose} aria-label={title}>
	<div class="head">
		<h2>{title}</h2>
		<button class="button button--quiet" type="button" onclick={onclose} aria-label="Fermer">✕</button>
	</div>
	{@render children()}
</dialog>

<style>
	dialog {
		width: min(32rem, calc(100vw - 2rem));
		max-height: calc(100dvh - 2rem);
		padding: 1.2rem;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
		box-shadow: 0 20px 60px rgb(0 0 0 / 0.3);
	}
	dialog::backdrop {
		background: rgb(0 0 0 / 0.45);
	}
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		margin-bottom: 0.9rem;
	}
	h2 {
		font-size: 1.15rem;
	}
</style>
