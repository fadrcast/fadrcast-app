<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import X from '@lucide/svelte/icons/x';
	import { setContext, type Snippet } from 'svelte';
	let {
		title,
		wide = false,
		onclose,
		children
	}: {
		title: string;
		/** Room for two columns, see `.columns`. */
		wide?: boolean;
		onclose: () => void;
		children: Snippet;
	} = $props();

	/** A form in a dialog adds a way out next to its button. */
	setContext('dialog', { close: () => onclose() });

	function open(dialog: HTMLDialogElement) {
		dialog.showModal();
	}
</script>

<dialog class={{ wide }} {@attach open} {onclose} aria-label={title}>
	<div class="head">
		<h2>{title}</h2>
		<button
			class="button button--quiet button--icon"
			type="button"
			onclick={onclose}
			aria-label="Fermer"
			title="Fermer"
		>
			<X aria-hidden="true" />
		</button>
	</div>
	<div class="body">{@render children()}</div>
</dialog>

<style>
	dialog {
		width: min(32rem, calc(100vw - 2rem));
		max-height: calc(100dvh - 2rem);
		padding: 0;
		border: 1px solid var(--line);
		border-radius: var(--radius);
		background: var(--surface);
		color: var(--ink);
		box-shadow: 0 20px 60px rgb(0 0 0 / 0.3);
		overscroll-behavior: contain;
		/* A field that takes the focus is not under the title, nor under the buttons. */
		scroll-padding-block: 4rem 5rem;
	}
	/* Two columns of 24rem. Under 48rem of screen they are one, and so is this. */
	@media (min-width: 48rem) {
		.wide {
			width: min(calc(52.4rem + 2px), calc(100vw - 2rem));
		}
	}
	dialog::backdrop {
		background: rgb(0 0 0 / 0.45);
	}
	.head {
		position: sticky;
		top: 0;
		z-index: 1;
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		/* The cross is level with the right edge of the fields. */
		padding: 0.8rem 0.6rem 0.6rem 1.2rem;
		background: var(--surface);
	}
	.body {
		padding: 0.2rem 1.2rem 1.2rem;
	}
	h2 {
		font-size: 1.1rem;
	}
</style>
