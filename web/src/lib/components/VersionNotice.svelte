<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { page } from '$app/state';
	import Icon from '#lib/components/Icon.svelte';
	import { failure, load, night, versions } from '#lib/versions.svelte.ts';

	const KEY = 'fadrcast-notice';
	let closed = $state(localStorage.getItem(KEY));
	// The radio does not depend on it: no message when it fails.
	load().catch(() => {});

	const notice = $derived.by(() => {
		const now = versions.now;
		if (!now || now.under_way) return;
		const failed = failure(now);
		if (failed) {
			return { id: `failed-${failed.id}`, text: `La mise à jour ${failed.to_version} a échoué.`, bad: true };
		}
		if (now.planned) {
			const { version, at } = now.planned;
			const text = `Fadrcast ${version} sera installée ${night(at, now.timezone)}.`;
			return { id: `planned-${version}-${at}`, text };
		}
		const last = now.newer[0];
		if (last) return { id: `new-${last.version}`, text: `Fadrcast ${last.version} est disponible.` };
	});

	function close(id: string) {
		localStorage.setItem(KEY, id);
		closed = id;
	}
</script>

{#if notice && notice.id !== closed && page.url.pathname !== '/server'}
	<div class={['notice', { bad: notice.bad }]} role="status">
		<p>{notice.text} <a href="/server">Voir</a></p>
		<button onclick={() => close(notice.id)}><Icon name="close" /> Masquer</button>
	</div>
{/if}

<style>
	.notice {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.3rem 1rem;
		padding: 0.35rem var(--gutter);
		background: var(--ink);
		color: var(--page);
	}
	.notice.bad {
		background: var(--critical-wash);
		color: var(--critical);
	}
	a,
	button {
		color: inherit;
		text-decoration: underline;
	}
	button {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		min-height: var(--control);
		padding: 0;
		border: 0;
		background: none;
		cursor: pointer;
	}
</style>
