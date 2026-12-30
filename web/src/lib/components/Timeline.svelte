<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Now, Play } from '#lib/api.ts';
	import { at, clock, named } from '#lib/format.ts';

	/** What was heard, what is on air and what comes, on a line of time. The page says the same in words. */
	let { now, time, history, until }: { now: Now; time: number; history: Play[]; until: number | null } =
		$props();

	let width = $state(0);
	const small = $derived(width < 768);
	/** Pixels a second: a title of three minutes is readable. */
	const scale = $derived(small ? 0.48 : Math.max(0.85, width / 1500));
	const start = $derived(time - (small ? 0.14 : 0.3) * (width / scale));
	const end = $derived(start + width / scale);
	const x = (unix: number) => (unix - start) * scale;

	type Segment = { from: number; to: number; title: string; whole: string; length: boolean; is: string };

	const segments = $derived.by(() => {
		const all: Segment[] = [];
		for (const play of history.toReversed()) {
			const title = play.interruption ?? play.title;
			const last = all.at(-1);
			// An interruption is several files, but one thing.
			if (play.interruption && last?.title === title && play.started_at - last.to < 5)
				last.to = play.ended_at!;
			else
				all.push({
					from: play.started_at,
					to: play.ended_at!,
					title,
					whole: play.interruption ?? named(play),
					length: true,
					is: 'past'
				});
		}
		if (now.on_air) {
			const { on_air } = now;
			all.push({
				from: on_air.started_at,
				to: Math.max(until ?? Infinity, time),
				title: on_air.interruption ?? on_air.title,
				whole: on_air.interruption ?? named(on_air),
				length: until !== null,
				is: 'on'
			});
		}
		const running = now.engine.state === 'running';
		const coming = now.upcoming.filter((item) => running && item.at !== null && item.kind !== 'clock');
		coming.forEach((item, index) => {
			const to = item.ends_at ?? coming[index + 1]?.at;
			all.push({
				from: item.at!,
				to: to ?? item.at! + 150,
				title: item.title,
				whole: named(item),
				length: !!to,
				is: item.on_time ? 'fixed' : 'next'
			});
		});
		const last = all.at(-1);
		const later = now.interruption;
		if (running && until !== null && later && later.at >= (last?.to ?? 0)) {
			all.push({
				from: later.at,
				to: later.at + 150,
				title: later.name,
				whole: later.name,
				length: false,
				is: 'fixed'
			});
		}
		return all.filter(({ from, to }) => to > start && from < end);
	});

	/** Where nothing is chosen yet, and why. */
	const free = $derived.by(() => {
		const from = Math.max(time, ...segments.filter(({ length }) => length).map(({ to }) => to));
		const to = Math.min(
			end,
			...segments.filter((segment) => segment.from >= from).map((segment) => segment.from)
		);
		const { state } = now.engine;
		const text =
			state === 'stopped'
				? 'La radio est hors antenne'
				: state === 'error'
					? 'Le flux est coupé'
					: state === 'starting'
						? 'La radio démarre'
						: !now.on_air
							? 'Le premier morceau arrive'
							: until === null
								? ''
								: now.clock
									? `La clock ${now.clock.name} choisit la suite`
									: 'La suite est tirée au hasard';
		return { from: from === time ? time + 40 / scale : from, to, text };
	});

	const hours = $derived.by(() => {
		const marks: number[] = [];
		for (let mark = Math.ceil(start / 300) * 300; mark < end; mark += 300) {
			// Not under the time of the needle, nor cut by the edge.
			if (Math.abs(x(mark) - x(time)) > 75 && x(mark) < width - 55) marks.push(mark);
		}
		return marks;
	});
	const text = (unix: number) => at(unix, now.station.timezone);
</script>

<div class="air" aria-hidden="true" bind:clientWidth={width}>
	{#if width}
		{#each hours as mark (mark)}<span class="hour" style:left="{x(mark)}px">{text(mark)}</span>{/each}
		<div class="needle" style:left="{x(time)}px"><b>{text(time)}</b></div>
		<div class="strip">
			{#each segments as { from, to, title, whole, length, is } (`${from} ${title}`)}
				{const left = $derived(Math.max(x(from), 0) + 1.5)}
				{const wide = $derived(Math.min(x(to), width) - left - 1.5)}
				<div
					class={['segment', is]}
					style:left="{left}px"
					style:width="{Math.max(wide, 2)}px"
					title="{text(from)} {whole}"
				>
					{#if is === 'on'}<i style:width="{x(time) - left}px"></i>{/if}
					{#if wide > 44}
						<span class={{ short: wide < 90 }}>{title}</span>
						{#if length && wide > 60 && x(from) >= 0}<small>{clock(to - from)}</small>{/if}
					{/if}
				</div>
			{/each}
			{#if free.text && x(free.to) - x(free.from) > 110}
				<p style:left="{x(free.from)}px" style:width="{x(free.to) - x(free.from)}px">{free.text}</p>
			{/if}
		</div>
	{/if}
</div>

<style>
	.air {
		position: relative;
		height: 12.5rem;
		background: var(--air);
		color: var(--air-ink);
		overflow: hidden;
	}
	.hour {
		position: absolute;
		top: 0.75rem;
		padding-left: 0.5rem;
		border-left: 1.5px solid;
		font-size: 0.9rem;
		font-weight: 600;
		line-height: 1.1rem;
		font-variant-numeric: tabular-nums;
	}
	.needle {
		position: absolute;
		inset-block: 0;
		border-left: 2.5px solid;
		translate: -50%;
	}
	.needle b {
		position: absolute;
		top: 0.45rem;
		left: -1.8rem;
		width: 3.5rem;
		border-radius: var(--radius);
		background: var(--air-ink);
		color: var(--air);
		font-weight: 750;
		line-height: 1.75rem;
		text-align: center;
		font-variant-numeric: tabular-nums;
	}
	.strip {
		position: absolute;
		inset: 2.65rem 0 1.4rem;
	}
	.segment,
	p {
		position: absolute;
		inset-block: 0;
		padding: 0.65rem 0.6rem;
		font-stretch: 88%;
		line-height: 1.2;
	}
	.segment {
		border-radius: var(--radius);
		background: var(--air-soft);
		font-weight: 600;
		overflow: hidden;
	}
	.segment:not(:has(span)) {
		padding: 0;
	}
	.segment span {
		position: relative;
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 4;
		line-clamp: 4;
		overflow: hidden;
		overflow-wrap: anywhere;
		hyphens: auto;
	}
	.segment .short {
		font-size: 0.87rem;
		font-stretch: 78%;
	}
	small {
		position: absolute;
		left: 0.6rem;
		bottom: 0.55rem;
		font-size: 0.87rem;
		font-weight: 500;
		font-variant-numeric: tabular-nums;
	}
	.past {
		background: var(--air);
		box-shadow: inset 0 0 0 1.5px var(--air-line);
	}
	.on {
		background: var(--accent);
		color: var(--accent-ink);
		font-weight: 750;
	}
	/* What was heard of it already. */
	i {
		position: absolute;
		inset: 0 auto 0 0;
		background: var(--air-heard);
	}
	.fixed {
		background: var(--page);
		color: var(--ink);
		box-shadow: inset 0 0 0 2px var(--ink);
	}
	p {
		font-weight: 500;
	}
	@media (max-width: 48rem) {
		.air {
			height: 11rem;
		}
	}
</style>
