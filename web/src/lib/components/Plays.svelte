<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Cut, Play } from '#lib/api.ts';
	import { clock, kind, named } from '#lib/format.ts';
	import { why } from '#lib/reasons.ts';

	/** What went on air, or would, and why. */
	let { plays, when, cuts = [] }: { plays: Play[]; when: (unix: number) => string; cuts?: Cut[] } = $props();

	const cut = $derived(new Map(cuts.map((cut) => [cut.play_id, cut])));
</script>

<div class="table-wrap">
	<table class="table">
		<thead>
			<tr>
				<th>Heure</th><th>Titre</th><th class="wide">Type</th><th class="wide">Pourquoi</th><th
					class="number"
				>
					Durée
				</th>
			</tr>
		</thead>
		<tbody>
			{#each plays as play (play.id)}
				{const reason = $derived(why(play))}
				{const missing = $derived(cut.get(play.id))}
				<tr>
					<td class="time">{when(play.started_at)}</td>
					<td class="title">
						{named(play)}
						{#if missing}
							<span class="tag">Coupé {clock(missing.left)} avant la fin</span>
						{/if}
						{#if reason}<small class="muted narrow-only">{reason}</small>{/if}
					</td>
					<td class="wide">{kind(play.kind)}</td>
					<td class="wide why">{reason}</td>
					<td class="number">{play.ended_at ? clock(play.ended_at - play.started_at) : 'en cours'}</td>
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.time {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.title {
		min-width: 14rem;
	}
	.why {
		font-size: 0.87rem;
		color: var(--ink-2);
	}
	small {
		display: none;
		font-size: 0.87rem;
	}
	@media (max-width: 60rem) {
		.wide {
			display: none;
		}
		.title {
			min-width: 0;
		}
		small {
			display: block;
		}
	}
	@media (max-width: 40rem) {
		.time {
			width: 6.5rem;
			color: var(--ink-3);
			white-space: normal;
		}
	}
</style>
