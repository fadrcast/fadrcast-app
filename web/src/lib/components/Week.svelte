<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { DAYS, hour } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';

	let {
		timezone,
		day: content
	}: {
		timezone: string;
		/** What is in a day, from 0 (Monday), placed by its share of 24 hours. */
		day: Snippet<[number]>;
	} = $props();

	const DAY = 1440;
	/** Day and minute at the station, not in the browser. */
	const here = $derived.by(() => {
		const parts = new Intl.DateTimeFormat('en-GB', {
			timeZone: timezone,
			weekday: 'short',
			hour: '2-digit',
			minute: '2-digit',
			hourCycle: 'h23'
		}).formatToParts(live.time * 1000);
		const part = (type: string) => parts.find((part) => part.type === type)?.value ?? '';
		return {
			day: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'].indexOf(part('weekday')),
			minute: Number(part('hour')) * 60 + Number(part('minute'))
		};
	});

	let scroller = $state<HTMLElement>();
	/** On a phone, the week is wider than the screen: open it on today. */
	const today = $derived(here.day);
	$effect(() => {
		if (!scroller) return;
		const column = scroller.querySelectorAll<HTMLElement>('.day')[today];
		const hours = scroller.querySelector<HTMLElement>('.hours');
		if (column && hours) scroller.scrollLeft = column.offsetLeft - hours.offsetLeft - hours.offsetWidth - 8;
	});
</script>

<div class="scroll" bind:this={scroller}>
	<div class="week">
		<div class="hours" aria-hidden="true">
			{#each { length: 8 }, index}<span style:top="{(index / 8) * 100}%">{hour(index * 180)}</span>{/each}
		</div>
		{#each DAYS as name, day (day)}
			<div class={['day', { today: today === day }]}>
				<h2>{name}</h2>
				<div class="lane">
					{@render content(day)}
					{#if today === day}<div class="now" style:top="{(here.minute / DAY) * 100}%"></div>{/if}
				</div>
			</div>
		{/each}
	</div>
</div>

<style>
	.week {
		display: grid;
		grid-template-columns: 3rem repeat(7, minmax(6.5rem, 1fr));
		gap: 0.35rem;
		min-width: 52rem;
	}
	.scroll {
		position: relative;
		overflow-x: auto;
	}
	/* They stay in view when the days scroll under them. */
	.hours {
		position: sticky;
		left: 0;
		z-index: 2;
		height: 44rem;
		margin-top: 2rem;
		background: var(--page);
		color: var(--ink-3);
		font-size: 0.8rem;
		font-variant-numeric: tabular-nums;
	}
	.hours span {
		position: absolute;
		right: 0.35rem;
		line-height: 1;
		transform: translateY(-50%);
	}
	/* Its middle would be in the names of the days. */
	.hours span:first-child {
		transform: translateY(2px);
	}
	.day h2 {
		height: 2rem;
		padding-left: 0.2rem;
		font-size: 0.9rem;
		line-height: 2rem;
		color: var(--ink-2);
	}
	.today h2 {
		color: var(--accent);
	}
	.lane {
		position: relative;
		height: 44rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background:
			repeating-linear-gradient(
				to bottom,
				transparent 0 calc(12.5% - 1px),
				var(--line) calc(12.5% - 1px) 12.5%
			),
			var(--surface);
		overflow: hidden;
	}
	.now {
		position: absolute;
		inset-inline: 0;
		height: 2px;
		background: var(--accent);
		pointer-events: none;
	}
</style>
