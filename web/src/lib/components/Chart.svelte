<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import {
		BarController,
		BarElement,
		CategoryScale,
		Chart,
		Filler,
		LinearScale,
		LineController,
		LineElement,
		PointElement,
		Tooltip,
		type ChartConfiguration
	} from 'chart.js';

	Chart.register(
		BarController,
		BarElement,
		CategoryScale,
		Filler,
		LinearScale,
		LineController,
		LineElement,
		PointElement,
		Tooltip
	);

	interface Props {
		type: 'bar' | 'line';
		/** Read by those who do not see the chart. */
		label: string;
		points: { name: string; value: number | null; detail: string }[];
		tick?: (value: number) => string;
		max?: number;
		/** Too many points to draw each one. */
		dense?: boolean;
	}
	let {
		type,
		label,
		points,
		tick = (value) => value.toLocaleString('fr-FR'),
		max,
		dense = false
	}: Props = $props();

	let canvas: HTMLCanvasElement;
	let scheme = $state(0);
	$effect(() => {
		const dark = matchMedia('(prefers-color-scheme: dark)');
		const changed = () => scheme++;
		dark.addEventListener('change', changed);
		return () => dark.removeEventListener('change', changed);
	});

	/** A canvas does not understand `light-dark()`: let the browser choose first. */
	function colour(name: string) {
		canvas.style.color = `var(${name})`;
		return getComputedStyle(canvas).color;
	}

	function config(): ChartConfiguration {
		const [series, ink, muted, line, surface] = ['--series', '--ink', '--ink-3', '--line', '--surface'].map(
			colour
		) as [string, string, string, string, string];
		const font = { family: getComputedStyle(canvas).fontFamily, size: 12 };
		return {
			type,
			data: {
				labels: points.map(({ name }) => name),
				datasets: [
					{
						data: points.map(({ value }) => value),
						clip: 8,
						backgroundColor: type === 'bar' ? series : series.replace('rgb(', 'rgba(').replace(')', ', 0.1)'),
						...(type === 'bar'
							? { borderRadius: { topLeft: 4, topRight: 4 }, maxBarThickness: 24 }
							: {
									borderColor: series,
									borderWidth: 2,
									fill: true,
									pointRadius: dense ? 0 : 4,
									pointHoverRadius: 6,
									pointBackgroundColor: series,
									pointBorderColor: surface,
									pointBorderWidth: 2
								})
					}
				]
			},
			options: {
				responsive: true,
				maintainAspectRatio: false,
				animation: false,
				interaction: { mode: 'index', intersect: false },
				scales: {
					x: {
						grid: { display: false },
						border: { color: line },
						ticks: { color: muted, font, maxRotation: 0, autoSkipPadding: 14 }
					},
					y: {
						beginAtZero: true,
						max,
						grid: { color: line },
						border: { display: false },
						ticks: {
							color: muted,
							font,
							maxTicksLimit: 5,
							precision: 0,
							callback: (value) => tick(Number(value))
						}
					}
				},
				plugins: {
					tooltip: {
						displayColors: false,
						backgroundColor: ink,
						titleColor: surface,
						bodyColor: surface,
						titleFont: { ...font, weight: 600 },
						bodyFont: font,
						padding: 10,
						callbacks: { label: ({ dataIndex }) => points[dataIndex]?.detail ?? '' }
					}
				}
			}
		};
	}

	$effect(() => {
		void scheme;
		const chart = new Chart(canvas, config());
		return () => chart.destroy();
	});
</script>

<div role="img" aria-label={label}><canvas bind:this={canvas}></canvas></div>

<style>
	div {
		position: relative;
		height: 15rem;
	}
</style>
