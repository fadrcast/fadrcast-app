<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Field from './Field.svelte';

	let {
		keep = $bindable(),
		days = $bindable(),
		errors
	}: { keep: number | null; days: number | null; errors: Record<string, string> } = $props();
</script>

<Field
	label="Épisodes à garder"
	type="number"
	min="1"
	max="500"
	placeholder="Tous"
	hint="Les plus récents. Un épisode plus ancien est supprimé quand un nouveau arrive. Vide : tous."
	bind:value={keep}
	error={errors.keep}
/>
<Field
	label="Jours de diffusion après la publication"
	type="number"
	min="1"
	max="3650"
	placeholder="Sans limite"
	hint="Passé ce délai, un épisode ne passe plus à l’antenne. Vide : sans limite."
	bind:value={days}
	error={errors.days}
/>
