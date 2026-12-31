<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { getContext, tick, type Snippet } from 'svelte';
	import { ApiError } from '#lib/client.ts';
	import type { IconName } from './Icon.svelte';

	type State = { errors: Record<string, string>; busy: boolean };
	let {
		submit,
		label,
		danger = false,
		icon = danger ? 'delete' : 'save',
		children,
		extra
	}: {
		/** Sends the form. What it throws is shown next to the fields. */
		submit: () => Promise<unknown>;
		label: string;
		/** It deletes something for good. */
		danger?: boolean;
		/** The drawing on the button that sends. */
		icon?: IconName;
		children: Snippet<[State]>;
		extra?: Snippet;
	} = $props();

	const dialog = getContext<{ close: () => void } | undefined>('dialog');
	let form: HTMLFormElement;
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
			await tick();
			form?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
		} finally {
			busy = false;
		}
	}
</script>

<form bind:this={form} {onsubmit} novalidate>
	{@render children({ errors, busy })}
	{#if general && !Object.keys(errors).length}<p class="general" role="alert">{general}</p>{/if}
	<div class={['foot', { dialog }]}>
		<button class={['button', danger ? 'button--destroy' : 'button--primary']} disabled={busy}>
			<Icon name={icon} />
			{busy ? 'Un instant…' : label}
		</button>
		{#if dialog}<button class="button" type="button" onclick={dialog.close}>
				<Icon name="close" /> Annuler
			</button>{/if}
		{#if extra}<div class="extra">{@render extra()}</div>{/if}
	</div>
</form>

<style>
	form {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.9rem;
	}
	.general {
		color: var(--critical);
	}
	.foot {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
		margin-top: 0.3rem;
	}
	/* First for the keyboard, last for the eye. */
	.foot.dialog {
		position: sticky;
		bottom: 0;
		z-index: 1;
		flex-direction: row-reverse;
		/* Over the space under the form: always at hand, however long it is. */
		margin-bottom: -1.2rem;
		padding-block: 0.6rem 1.2rem;
		background: var(--surface);
	}
	/* Less room around the words of a narrow phone, so that the buttons stay on their line. */
	@media (max-width: 26rem) {
		.foot.dialog {
			gap: 0.4rem;
		}
		.foot.dialog :global(.button) {
			padding-inline: 0.5rem;
		}
	}
	.extra {
		display: flex;
		flex-wrap: wrap;
		gap: 0.6rem;
	}
	.dialog .extra {
		margin-right: auto;
	}
</style>
