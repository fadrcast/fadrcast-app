<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import ArrowDown from '@lucide/svelte/icons/arrow-down';
	import ArrowUp from '@lucide/svelte/icons/arrow-up';
	import Pencil from '@lucide/svelte/icons/pencil';
	import Plus from '@lucide/svelte/icons/plus';
	import type { InterruptionDetails } from '#lib/api.ts';
	import { call } from '#lib/client.ts';
	import { at } from '#lib/format.ts';
	import { warning, what, when } from '#lib/interruptions.ts';
	import { own } from '#lib/station.svelte.ts';
	import { attempt } from '#lib/toast.svelte.ts';

	let {
		interruptions,
		timezone,
		onedit,
		onchange
	}: {
		interruptions: InterruptionDetails[];
		timezone: string;
		/** `null` for a new one. */
		onedit: (interruption: InterruptionDetails | null) => void;
		onchange: () => void;
	} = $props();

	const move = (index: number, by: number) =>
		attempt(async () => {
			const ids = interruptions.map(({ id }) => id);
			ids.splice(index + by, 0, ...ids.splice(index, 1));
			await call('PUT', own('/interruptions/order'), { ids });
			onchange();
		});
</script>

<section class="card" id="interruptions">
	<div class="page-head">
		<div>
			<h2>Interruptions</h2>
			<p class="muted">
				Publicités, flash, top horaire : elles passent à leur heure, puis la clock reprend où elle en était.
			</p>
		</div>
		<button class="button" onclick={() => onedit(null)}>
			<Plus aria-hidden="true" /> Nouvelle interruption
		</button>
	</div>
	{#if interruptions.length}
		<ol>
			{#each interruptions as interruption, index (interruption.id)}
				{const alarm = $derived(interruption.active && warning(interruption.outlook))}
				<li class={{ paused: !interruption.active }}>
					<div class="text">
						<strong>{interruption.name}</strong>
						{#if !interruption.active}<span class="tag">En pause</span>{/if}
						<span class="tag">{interruption.on_time ? 'Heure pile' : 'Fin du titre'}</span>
						<p>{when(interruption)}</p>
						<p class="muted">{what(interruption)}</p>
						{#if interruption.next_at}
							<p class="muted">Prochaine : {at(interruption.next_at, timezone, { weekday: 'long' })}</p>
						{/if}
						{#if alarm}<p class="alarm">{alarm}</p>{/if}
					</div>
					<div class="icons">
						{#if interruptions.length > 1}
							<button
								class="button button--quiet button--icon"
								disabled={index === 0}
								onclick={() => move(index, -1)}
								aria-label="Passer « {interruption.name} » plus tôt"
								title="Plus tôt"
							>
								<ArrowUp aria-hidden="true" />
							</button>
							<button
								class="button button--quiet button--icon"
								disabled={index === interruptions.length - 1}
								onclick={() => move(index, 1)}
								aria-label="Passer « {interruption.name} » plus tard"
								title="Plus tard"
							>
								<ArrowDown aria-hidden="true" />
							</button>
						{/if}
						<button
							class="button button--quiet button--icon"
							onclick={() => onedit(interruption)}
							aria-label="Modifier « {interruption.name} »"
							title="Modifier"
						>
							<Pencil aria-hidden="true" />
						</button>
					</div>
				</li>
			{/each}
		</ol>
		{#if interruptions.length > 1}
			<p class="muted">À la même heure, elles se suivent dans cet ordre, celles à l’heure pile d’abord.</p>
		{/if}
	{/if}
</section>

<style>
	li {
		display: flex;
		justify-content: space-between;
		gap: 0.9rem;
		padding: 0.7rem 0;
		border-top: 1px solid var(--line);
	}
	.text {
		flex: 1;
		min-width: 0;
	}
	.paused .text {
		color: var(--ink-3);
	}
	.icons {
		align-self: start;
	}
	.alarm {
		color: var(--critical);
	}
</style>
