<script lang="ts">
	import { SectionCard } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import type { IndexerHandler } from '#lib/api/indexers.js';
	import ItemRow from '../ItemRow.svelte';
	import { mediaTypeSummary, type MediaTypeRow } from './media-types.js';
	import MediaTypeEditor from './MediaTypeEditor.svelte';

	let {
		types,
		handlers,
		mainOrder
	}: { types: MediaTypeRow[]; handlers: IndexerHandler[]; mainOrder: string } = $props();
	let editing = $state<MediaTypeRow | null>(null);
</script>

<SectionCard
	id="media-types"
	title="Media types and categories"
	help="Which site categories each kind searches, and usenet or torrents first per kind."
	advancedOnly
>
	{#each types as t (t.id)}
		<ItemRow title={t.name} sub={mediaTypeSummary(t, handlers)} onopen={() => (editing = t)} />
	{/each}
</SectionCard>

{#if editing}
	<MediaTypeEditor
		type={editing}
		{handlers}
		{mainOrder}
		onClose={() => (editing = null)}
		onSaved={invalidateAll}
	/>
{/if}
