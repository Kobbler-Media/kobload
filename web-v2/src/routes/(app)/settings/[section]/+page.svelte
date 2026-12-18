<script lang="ts">
	import DownloadersSection from '#lib/settings/providers/DownloadersSection.svelte';
	import SourcesSection from '#lib/settings/providers/SourcesSection.svelte';
	import { useFind } from '#lib/settings/find.svelte.js';

	let { data } = $props();
	useFind(['hash-index']);
</script>

{#if data.sources}
	<SourcesSection data={data.sources} />
{:else if data.downloaders}
	<DownloadersSection data={data.downloaders} />
{/if}
