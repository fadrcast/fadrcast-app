<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { DAYS } from '#lib/format.ts';
	let {
		value = $bindable(),
		label = 'Jours',
		error
	}: { value: number[]; label?: string; error?: string } = $props();
</script>

<fieldset>
	<legend>{label}</legend>
	{#each DAYS as day, index (day)}
		<label>
			<input type="checkbox" value={index} bind:group={value} /><span>{day.slice(0, 3)}</span>
		</label>
	{/each}
	{#if error}<p class="error">{error}</p>{/if}
</fieldset>

<style>
	fieldset {
		display: grid;
		grid-template-columns: repeat(7, minmax(0, 1fr));
		gap: 0.35rem;
		width: 100%;
		max-width: 24rem;
		margin: 0;
		padding: 0;
		border: 0;
	}
	legend {
		margin-bottom: 0.3rem;
		padding: 0;
		font-weight: 600;
		font-size: 0.9rem;
	}
	label {
		cursor: pointer;
	}
	input {
		position: absolute;
		opacity: 0;
	}
	label span {
		display: grid;
		place-items: center;
		min-height: var(--control);
		border: 1px solid var(--line-strong);
		border-radius: var(--radius);
	}
	label:hover input:not(:checked) + span {
		background: var(--sunken);
	}
	input:checked + span {
		border-color: transparent;
		background: var(--accent);
		color: var(--accent-ink);
	}
	input:focus-visible + span {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.error {
		grid-column: 1 / -1;
		color: var(--critical);
		font-size: 0.87rem;
	}
</style>
