<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import type { Release } from '#lib/api.ts';
	import { date } from '#lib/format.ts';

	let { release }: { release: Release } = $props();

	/** Addresses and `names` stand out. The rest is plain text. */
	const parts = (text: string) => text.split(/(https:\/\/[^\s)]*[^\s).,;:]|`[^`]+`)/);
	const day = $derived(date(Date.parse(`${release.date}T12:00:00Z`) / 1000, 'UTC'));
</script>

<article>
	<h3>
		{release.version} <time class="muted" datetime={release.date}>{day}</time>
	</h3>
	{#each release.sections as section (section.title)}
		<h4 class={{ warning: section.warning }}>{section.title}</h4>
		<ul>
			{#each section.items as item, index (index)}
				<li>
					{#each parts(item) as part, index (index)}{#if part.startsWith('https://')}<a href={part}>
								{part}
							</a>{:else if part.startsWith('`')}<code>{part.slice(1, -1)}</code>{:else}{part}{/if}{/each}
				</li>
			{/each}
		</ul>
	{/each}
</article>

<style>
	article {
		display: grid;
		gap: 0.35rem;
		max-width: 44rem;
	}
	h3 {
		font-size: 1.2rem;
	}
	time {
		font-size: 0.87rem;
		font-weight: 400;
	}
	h4 {
		margin: 0.5rem 0 0;
		font-size: 0.9rem;
		font-weight: 600;
	}
	.warning {
		color: var(--critical);
	}
	ul {
		display: grid;
		gap: 0.3rem;
		padding-left: 1.1rem;
		list-style: disc;
	}
	li,
	a {
		overflow-wrap: anywhere;
	}
</style>
