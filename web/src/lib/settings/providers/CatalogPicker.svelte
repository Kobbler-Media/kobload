<script lang="ts">
	import Search from '@lucide/svelte/icons/search';
	import { ProviderGrid } from '@koblibs/ui';
	import type { CatalogEntry } from '#lib/api/types.js';
	import { catalogTiles, shortlist } from './checks.js';

	let {
		items,
		value = $bindable(),
		label,
		other = { id: 'other', name: 'Something else', sub: 'Type the details yourself' },
		placeholder = 'Search providers',
		onpick
	}: {
		items: CatalogEntry[];
		/** A catalogue id, "other", or undefined before a choice. */
		value?: string;
		label: string;
		other?: { id: string; name: string; sub?: string } | null;
		placeholder?: string;
		onpick: (entry: CatalogEntry | null) => void;
	} = $props();

	let q = $state('');
	const list = $derived(shortlist(items, q));
	/* Keep the picked tile on screen while the search moves on. */
	const shown = $derived(
		value && !list.shown.some((e) => e.id === value)
			? [...list.shown, ...items.filter((e) => e.id === value)]
			: list.shown
	);
	const id = $props.id();

	function pick(picked: string) {
		onpick(items.find((e) => e.id === picked) ?? null);
	}
</script>

<div class="picker">
	{#if items.length > 8}
		<label class="search" for={id}>
			<Search size={16} aria-hidden="true" />
			<input {id} class="bare" type="search" bind:value={q} {placeholder} autocomplete="off" />
		</label>
	{/if}
	<ProviderGrid items={catalogTiles(shown)} bind:value {label} {other} onchange={pick} />
	{#if list.more > 0}
		<p class="more">{list.more} more. Search to find yours.</p>
	{/if}
</div>

<style>
	.picker {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}
	.search {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: var(--hit);
		padding: 0 16px;
		border-radius: var(--pill);
		border: 1px solid var(--line);
		background: var(--elev2);
		color: var(--text-lo);
	}
	.bare {
		flex: 1;
		min-width: 0;
		border: 0;
		background: none;
		color: var(--text-hi);
		font: inherit;
		outline: none;
		min-height: var(--hit);
	}
	.search:focus-within {
		border-color: var(--action);
	}
	.more {
		margin: 0;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
</style>
