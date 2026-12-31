<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import Icon from '#lib/components/Icon.svelte';
	import { choose, theme } from '#lib/theme.svelte.ts';

	const themes = [
		{ value: 'light', name: 'Clair', icon: 'light_mode' },
		{ value: 'dark', name: 'Sombre', icon: 'dark_mode' },
		{ value: 'auto', name: 'Auto', icon: 'brightness_auto' }
	] as const;
	const group = $props.id();
</script>

<!-- A line drawn above a fieldset goes through its legend. -->
<div>
	<fieldset>
		<legend>Thème</legend>
		{#each themes as { value, name, icon } (value)}
			<label>
				<input
					type="radio"
					name={group}
					{value}
					checked={theme.chosen === value}
					onchange={() => choose(value)}
				/>
				<Icon name={icon} />
				{name}
			</label>
		{/each}
	</fieldset>
</div>

<style>
	fieldset {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		margin: 0;
		padding: 0;
		border: 0;
	}
	/* Level with the words of the entries around it. */
	legend {
		padding: 0 0.65rem 0.35rem;
		color: var(--ink-3);
	}
	label {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.35rem;
		height: var(--control);
		border: 1px solid var(--line-strong);
		border-inline-start-width: 0;
		color: var(--ink-2);
		cursor: pointer;
	}
	label:first-of-type {
		border-inline-start-width: 1px;
		border-radius: var(--radius) 0 0 var(--radius);
	}
	label:last-of-type {
		border-radius: 0 var(--radius) var(--radius) 0;
	}
	label:hover {
		background: var(--sunken);
		color: var(--ink);
	}
	label:has(:checked) {
		background: var(--accent-wash);
		color: var(--ink);
		font-weight: 700;
	}
	label:has(:focus-visible) {
		position: relative;
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}
</style>
