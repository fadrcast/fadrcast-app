<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	let {
		value = $bindable(),
		label = 'Volume du fond',
		hint,
		error
	}: {
		/** Decibels under the voices. */
		value: number;
		label?: string;
		hint?: string;
		error?: string;
	} = $props();
	const id = $props.id();
</script>

<label class="field narrow">
	<span>{label} : {value} dB sous les voix</span>
	<!-- Louder to the right. -->
	<input
		type="range"
		min="-40"
		max="-6"
		step="1"
		aria-valuetext="{value} décibels sous les voix"
		aria-describedby={error || hint ? `${id}-help` : undefined}
		bind:value={() => -value, (level) => (value = -level)}
	/>
	<span class="ends" aria-hidden="true"><span>Discret</span><span>Fort</span></span>
	{#if error}<span class="error" id="{id}-help" role="alert">{error}</span>
	{:else if hint}<small id="{id}-help">{hint}</small>{/if}
</label>

<style>
	.ends {
		display: flex;
		justify-content: space-between;
		color: var(--ink-3);
		font-size: 0.8rem;
	}
</style>
