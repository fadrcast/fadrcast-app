<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { PlaylistMode } from '#lib/api.ts';
	let { value = $bindable(), onchange }: { value: PlaylistMode; onchange?: () => void } = $props();
	const id = $props.id();
</script>

<fieldset>
	<legend class="sr-only">Ordre de lecture</legend>
	<label class="check">
		<input type="radio" name={id} value="shuffle" bind:group={value} {onchange} />
		<span>Aléatoire <small class="muted">sans répéter un morceau trop vite</small></span>
	</label>
	<label class="check">
		<input type="radio" name={id} value="sequential" bind:group={value} {onchange} />
		<span>Dans l’ordre <small class="muted">puis on recommence au début</small></span>
	</label>
</fieldset>

<style>
	fieldset {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.4rem;
		margin: 0;
		padding: 0;
		border: 0;
	}
</style>
