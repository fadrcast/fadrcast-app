<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { HTMLInputAttributes } from 'svelte/elements';
	let {
		label,
		hint,
		error,
		value = $bindable(),
		...rest
	}: { label: string; hint?: string; error?: string } & HTMLInputAttributes = $props();
	const id = $props.id();
</script>

<label class="field">
	<span>{label}</span>
	<input
		class="input"
		bind:value
		aria-invalid={!!error}
		aria-describedby={error || hint ? `${id}-help` : undefined}
		{...rest}
	/>
	{#if error}<span class="error" id="{id}-help" role="alert">{error}</span>
	{:else if hint}<small id="{id}-help">{hint}</small>{/if}
</label>
