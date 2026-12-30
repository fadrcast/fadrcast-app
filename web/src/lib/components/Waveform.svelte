<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { MediaQuery } from 'svelte/reactivity';
	import type { Point, Points } from '#lib/api.ts';
	import { ALL_POINTS, POINTS, bounds, clamp, precise } from '#lib/mixing.svelte.ts';

	let {
		waveform,
		duration,
		points,
		view = $bindable(),
		cursor = $bindable(),
		head,
		onmove
	}: {
		/** Highest sample of each 20 ms, from 0 to 255. */
		waveform: Uint8Array;
		duration: number;
		points: Points;
		/** The part that is shown, in milliseconds. */
		view: { from: number; to: number };
		cursor: number;
		/** What is being heard. */
		head: number | null;
		onmove: (point: Point, at: number) => void;
	} = $props();

	const BLOCK = 20;
	const SHORTEST = 4000;
	const dark = new MediaQuery('(prefers-color-scheme: dark)');
	let main = $state<HTMLCanvasElement>();
	let whole = $state<HTMLCanvasElement>();
	let width = $state(0);

	const start = $derived(points.start ?? 0);
	const end = $derived(points.end ?? duration);
	const percent = (at: number) => ((at - view.from) / (view.to - view.from)) * 100;
	const visible = (at: number) => at >= view.from && at <= view.to;
	// Quiet files would be a flat line.
	const highest = $derived(waveform.reduce((highest, peak) => Math.max(highest, peak), 1));

	function draw(canvas: HTMLCanvasElement | undefined, from: number, to: number) {
		void dark.current;
		if (!canvas || !width) return;
		const scale = devicePixelRatio;
		canvas.width = width * scale;
		canvas.height = canvas.clientHeight * scale;
		const pen = canvas.getContext('2d')!;
		const style = getComputedStyle(canvas);
		const [played, skipped] = [style.getPropertyValue('color'), style.getPropertyValue('border-color')];
		const middle = canvas.height / 2;
		for (let x = 0; x < canvas.width; x++) {
			const at = from + (x / canvas.width) * (to - from);
			const first = Math.floor(at / BLOCK);
			const last = Math.max(first + 1, Math.ceil((at + (to - from) / canvas.width) / BLOCK));
			let peak = 0;
			for (let block = first; block < last; block++) peak = Math.max(peak, waveform[block] ?? 0);
			const height = Math.max(scale, (peak / highest) * canvas.height * 0.94);
			pen.fillStyle = at >= start && at < end ? played : skipped;
			pen.fillRect(x, middle - height / 2, 1, height);
		}
	}
	$effect(() => draw(main, view.from, view.to));
	$effect(() => draw(whole, 0, duration));

	/** Show this part, or the closest one that fits. */
	export function show(from: number, length: number) {
		length = Math.min(Math.max(length, SHORTEST), duration);
		from = Math.min(Math.max(from, 0), duration - length);
		view = { from, to: from + length };
	}
	export function zoom(factor: number, around = (view.from + view.to) / 2) {
		const length = Math.min(Math.max((view.to - view.from) * factor, SHORTEST), duration);
		show(around - ((around - view.from) / (view.to - view.from)) * length, length);
	}

	function time(event: MouseEvent, canvas: Element, { from, to } = view) {
		const box = canvas.getBoundingClientRect();
		return from + ((event.clientX - box.left) / box.width) * (to - from);
	}

	function wheel(event: WheelEvent) {
		event.preventDefault();
		if (event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)) {
			const length = view.to - view.from;
			show(view.from + ((event.deltaX || event.deltaY) / width) * length, length);
		} else zoom(event.deltaY > 0 ? 1.25 : 0.8, time(event, main!));
	}

	const move = (point: Point, at: number) => onmove(point, clamp(at, bounds(point, points, duration)));

	function keys(event: KeyboardEvent, point: Point) {
		const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
		if (!step) return;
		event.preventDefault();
		move(point, points[point]! + step * (event.shiftKey ? 200 : 10));
	}

	const held = (event: PointerEvent) => event.currentTarget as Element;
	const holds = (event: PointerEvent) => held(event).hasPointerCapture(event.pointerId);

	function browse(event: PointerEvent) {
		const length = view.to - view.from;
		show(time(event, whole!, { from: 0, to: duration }) - length / 2, length);
	}
</script>

<div class="waveform" bind:clientWidth={width}>
	<div class="main">
		<canvas
			bind:this={main}
			onwheel={wheel}
			onpointerdown={(event) => (cursor = clamp(time(event, held(event)), [0, duration]))}
		></canvas>
		{#if points.next !== null && percent(points.next) < 100 && percent(end) > 0}
			{const left = $derived(Math.max(0, percent(points.next)))}
			<div class="together" style:left="{left}%" style:width="{Math.min(100, percent(end)) - left}%"></div>
		{/if}
		{#if visible(cursor)}<div class="cursor" style:left="{percent(cursor)}%"></div>{/if}
		{#if head !== null && visible(head)}<div class="head" style:left="{percent(head)}%"></div>{/if}
		{#each ALL_POINTS as point (point)}
			{const at = $derived(points[point])}
			{#if at !== null && visible(at)}
				<button
					type="button"
					class={['marker', point]}
					style:left="{percent(at)}%"
					role="slider"
					aria-label={POINTS[point].name}
					aria-valuemin="0"
					aria-valuemax={duration}
					aria-valuenow={at}
					aria-valuetext={precise(at)}
					onkeydown={(event) => keys(event, point)}
					onpointerdown={(event) => held(event).setPointerCapture(event.pointerId)}
					onpointermove={(event) => holds(event) && move(point, time(event, main!))}
				>
					<span>{POINTS[point].short}</span>
				</button>
			{/if}
		{/each}
	</div>
	<div class="whole">
		<canvas
			bind:this={whole}
			onpointerdown={(event) => {
				held(event).setPointerCapture(event.pointerId);
				browse(event);
			}}
			onpointermove={(event) => holds(event) && browse(event)}
		></canvas>
		<div
			class="shown"
			style:left="{(view.from / duration) * 100}%"
			style:width="{((view.to - view.from) / duration) * 100}%"
		></div>
	</div>
</div>

<style>
	.waveform {
		display: grid;
		gap: 0.5rem;
	}
	.main,
	.whole {
		position: relative;
		overflow: hidden;
		border-radius: var(--radius);
		background: var(--sunken);
	}
	canvas {
		display: block;
		width: 100%;
		/* Read by the drawing: played, then skipped. */
		color: var(--ink-3);
		border-color: var(--line-strong);
		touch-action: none;
	}
	.main canvas {
		height: 12rem;
		cursor: text;
	}
	.whole canvas {
		height: 2.6rem;
		cursor: pointer;
	}
	.together,
	.cursor,
	.head,
	.shown {
		position: absolute;
		inset-block: 0;
		pointer-events: none;
	}
	.together {
		background: color-mix(in oklab, var(--live) 45%, transparent);
	}
	.cursor {
		border-left: 1px dashed var(--ink-2);
	}
	.head {
		border-left: 2px solid var(--ink);
	}
	.shown {
		border: 2px solid var(--ink-2);
		border-radius: var(--radius);
	}
	.marker {
		position: absolute;
		inset-block: 0;
		display: flex;
		align-items: flex-start;
		width: 1.1rem;
		margin-left: -0.55rem;
		padding: 0;
		border: 0;
		background: linear-gradient(var(--accent), var(--accent)) center / 2px 100% no-repeat;
		cursor: ew-resize;
		touch-action: none;
	}
	.marker span {
		position: absolute;
		left: 50%;
		padding: 0.05rem 0.4rem;
		background: var(--accent);
		color: var(--accent-ink);
		font-size: 0.72rem;
		font-weight: 600;
		white-space: nowrap;
		pointer-events: none;
	}
	/* Close to each other, they stay readable. */
	.marker.intro span {
		top: 1.5rem;
	}
	.marker.end span {
		right: 50%;
		bottom: 0;
		left: auto;
	}
	.marker.next span {
		right: 50%;
		left: auto;
	}
</style>
