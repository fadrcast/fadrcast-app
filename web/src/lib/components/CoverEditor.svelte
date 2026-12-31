<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { call } from '#lib/client.ts';
	import { attempt } from '#lib/toast.svelte.ts';
	import Cover from './Cover.svelte';

	let {
		cover = $bindable(),
		url,
		hint,
		onchange
	}: { cover: string | null; url: string; hint: string; onchange?: () => void } = $props();
	let picker = $state<HTMLInputElement>();
	let busy = $state(false);

	async function save(method: 'POST' | 'DELETE', body?: FormData) {
		busy = true;
		await attempt(async () => {
			({ cover } = await call<{ cover: string | null }>(method, url, body));
			onchange?.();
		});
		busy = false;
		if (picker) picker.value = '';
	}

	function send(files: FileList | null) {
		if (!files?.[0]) return;
		const body = new FormData();
		body.append('image', files[0]);
		return save('POST', body);
	}
</script>

<div class="editor">
	<div class="preview"><Cover {cover} size="large" /></div>
	<div>
		<p class="muted">{hint}</p>
		<div class="row">
			<button class="button" type="button" disabled={busy} onclick={() => picker?.click()}>
				<Icon name="image" />
				{busy ? 'Un instant…' : cover ? 'Changer l’image' : 'Choisir une image'}
			</button>
			{#if cover}
				<button class="button" type="button" disabled={busy} onclick={() => save('DELETE')}>
					<Icon name="delete" /> Retirer
				</button>
			{/if}
		</div>
		<input
			bind:this={picker}
			type="file"
			accept="image/jpeg,image/png,image/webp,image/gif"
			aria-label="Image"
			hidden
			onchange={(event) => send(event.currentTarget.files)}
		/>
	</div>
</div>

<style>
	.editor {
		display: flex;
		align-items: center;
		gap: 1rem;
	}
	.preview {
		flex: none;
		width: 6.5rem;
	}
	p {
		margin-bottom: 0.6rem;
		font-size: 0.87rem;
	}
</style>
