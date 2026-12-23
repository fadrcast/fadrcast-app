<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { goto } from '$app/navigation';
	import { current, own } from '#lib/station.svelte.ts';

	// Straight to the last station, or to the team where the first one is to be created.
	$effect(() => {
		goto(current.station ? own('') : '/teams', { replaceState: true });
	});
</script>
