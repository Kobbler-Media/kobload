<script lang="ts">
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import type { Want } from '#lib/api/wanted.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import { toggled } from '#lib/ui/sets.js';
	import WantRow from './WantRow.svelte';
	import { groupSummary, groupWants } from './want.js';

	let {
		wants,
		rules,
		selecting,
		selected,
		expandAll,
		ontoggle,
		onselect
	}: {
		wants: Want[];
		rules: (w: Want) => string | undefined;
		selecting: boolean;
		selected: Set<string>;
		/** Open every group, e.g. while searching. */
		expandAll: boolean;
		ontoggle: (ids: string[], on: boolean) => void;
		onselect: (id: string) => void;
	} = $props();

	const groups = $derived(groupWants(wants));
	let open = $state(new Set<string>());

	function flip(key: string) {
		open = toggled(open, key);
	}
</script>

<ul class="list">
	{#each groups as g (g.key)}
		{#if g.wants.length === 1}
			{const w = $derived(g.wants[0])}
			<WantRow
				want={w}
				rules={rules(w)}
				{selecting}
				selected={selected.has(w.id)}
				ontoggle={() => ontoggle([w.id], !selected.has(w.id))}
				onlongpress={() => onselect(w.id)}
			/>
		{:else}
			{const ids = $derived(g.wants.map((w) => w.id))}
			{const all = $derived(ids.every((id) => selected.has(id)))}
			{const isOpen = $derived(expandAll || open.has(g.key))}
			<li class="group">
				<div class="ghead">
					{#if selecting}
						<label class="check-hit">
							<input
								type="checkbox"
								checked={all}
								onchange={() => ontoggle(ids, !all)}
								aria-label="Select all of {g.label}"
							/>
						</label>
					{/if}
					<button type="button" class="gbtn" aria-expanded={isOpen} onclick={() => flip(g.key)}>
						<KindTile kind={g.kind} />
						<span class="glabel">
							<span class="title">{g.label}</span>
							<span class="muted sub">{g.wants.length} wanted · {groupSummary(g.wants)}</span>
						</span>
						<ChevronDown size={18} class={isOpen ? 'chev open' : 'chev'} aria-hidden="true" />
					</button>
				</div>
				{#if isOpen}
					<ul class="inner">
						{#each g.wants as w (w.id)}
							<WantRow
								want={w}
								rules={rules(w)}
								{selecting}
								selected={selected.has(w.id)}
								ontoggle={() => ontoggle([w.id], !selected.has(w.id))}
								onlongpress={() => onselect(w.id)}
							/>
						{/each}
					</ul>
				{/if}
			</li>
		{/if}
	{/each}
</ul>

<style>
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		overflow: hidden;
	}
	.group {
		border-top: 1px solid var(--line-soft);
	}
	.group:first-child {
		border-top: 0;
	}
	.ghead {
		display: flex;
		align-items: center;
	}
	.gbtn {
		flex: 1;
		min-width: 0;
		display: flex;
		align-items: center;
		gap: var(--s4);
		padding: var(--s3) var(--s4);
		min-height: 72px;
		text-align: left;
	}
	.gbtn:hover {
		background: color-mix(in srgb, var(--text-hi) 4%, transparent);
	}
	.glabel {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.title {
		font-weight: 600;
	}
	.sub {
		font-size: var(--fs-sm);
	}
	.gbtn :global(.chev) {
		color: var(--text-lo);
		transition: transform 0.15s;
	}
	.gbtn :global(.chev.open) {
		transform: rotate(180deg);
	}
	.inner {
		list-style: none;
		margin: 0;
		padding: 0 0 0 var(--s5);
		border-top: 1px solid var(--line-soft);
	}
	@media (max-width: 720px) {
		.gbtn {
			padding: var(--s3);
			gap: var(--s3);
		}
		.inner {
			padding-left: var(--s3);
		}
	}
</style>
