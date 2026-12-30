<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { DAY, DAYS, localTime } from '#lib/format.ts';
	import { live } from '#lib/live.svelte.ts';

	let {
		timezone,
		day: content
	}: {
		timezone: string;
		/** What is in a day, from 0 (Monday), placed by its share of 24 hours. */
		day: Snippet<[number]>;
	} = $props();

	const here = $derived(localTime(live.time, timezone));

	let scroller = $state<HTMLElement>();
	/** On a phone, a day is wider than the screen: open it on this hour. */
	const hour = $derived(Math.floor(here.minute / 60));
	$effect(() => {
		const lane = scroller?.querySelector<HTMLElement>('.lane');
		if (scroller && lane) scroller.scrollLeft = (Math.max(0, hour - 1) / 24) * lane.offsetWidth;
	});
</script>

<div class="scroll" bind:this={scroller}>
	<div class="week">
		<div class="corner"></div>
		<div class="hours" aria-hidden="true">
			{#each { length: 9 }, index}<span style:left="{(index / 8) * 100}%">{index * 3} h</span>{/each}
		</div>
		{#each DAYS as name, day (day)}
			<h2 class={{ today: here.day === day }}>
				<span class="long">{name}</span><span class="abbreviated" aria-hidden="true">{name.slice(0, 3)}</span>
			</h2>
			<div class="lane">
				{@render content(day)}
				{#if here.day === day}<div class="now" style:left="{(here.minute / DAY) * 100}%"></div>{/if}
			</div>
		{/each}
	</div>
</div>

<style>
	.scroll {
		position: relative;
		overflow-x: auto;
	}
	.week {
		display: grid;
		--names: 6rem;
		grid-template-columns: var(--names) minmax(0, 1fr);
		min-width: 56rem;
	}
	.hours {
		position: relative;
		height: 1.8rem;
		color: var(--ink-2);
		font-size: 0.87rem;
		font-variant-numeric: tabular-nums;
	}
	.hours span {
		position: absolute;
		white-space: nowrap;
		translate: -50%;
	}
	.hours span:first-child {
		translate: 0;
	}
	.hours span:last-child {
		translate: -100%;
	}
	/* They stay in view when the hours scroll under them. */
	h2,
	.corner {
		position: sticky;
		left: 0;
		z-index: 2;
		background: var(--page);
	}
	h2 {
		display: flex;
		align-items: center;
		font-size: 1rem;
		font-weight: 600;
	}
	.today {
		font-weight: 800;
	}
	h2,
	.lane {
		border-top: 1px solid var(--line);
	}
	.lane {
		position: relative;
		height: 4.6rem;
	}
	.now {
		position: absolute;
		inset-block: 0;
		border-left: 2.5px solid var(--ink);
		translate: -50%;
		pointer-events: none;
	}
	.abbreviated {
		display: none;
	}
	@media (max-width: 48rem) {
		.week {
			--names: 3rem;
		}
		.long {
			position: absolute;
			clip-path: inset(50%);
		}
		.abbreviated {
			display: inline;
		}
	}
</style>
