<!-- SPDX-License-Identifier: AGPL-3.0-only -->
<script lang="ts">
	import { page } from '$app/state';
</script>

<div class="empty">
	<h1>{page.status === 404 ? 'Cette page n’existe pas' : 'Cette page a rencontré un problème'}</h1>
	<p><a href="/">Revenir à l’accueil</a></p>
</div>
