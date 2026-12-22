<script lang="ts">
	import { formatBytes, ScoreBar, Segmented, Switch } from '@koblibs/ui';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import type { LoggedRelease } from '#lib/api/logs.js';
	import { toggled } from '#lib/ui/sets.js';
	import ReleaseExpanded from './ReleaseExpanded.svelte';
	import { decision, isRejected, type Thing } from './scoring.js';

	let {
		releases,
		thing,
		grabbed,
		learned,
		compare = $bindable(false),
		picked = $bindable([])
	}: {
		/** Already ranked. */
		releases: LoggedRelease[];
		thing: Thing;
		grabbed: boolean;
		learned: Set<string>;
		compare: boolean;
		picked: string[];
	} = $props();

	const RULED_OUT_SHOWN = 2;

	let view = $state('all');
	let filter = $state('');
	let open = $state<Set<string>>(new Set());
	let allOut = $state(false);

	const best = $derived(releases.find((r) => r.is_best));
	const right = $derived(releases.filter((r) => !isRejected(r)));
	const out = $derived(releases.filter(isRejected));
	const rank = $derived(new Map(releases.map((r, i) => [r.id, i + 1])));
	const rightWord = $derived(thing === 'match' ? 'Good matches' : `Right ${thing}`);

	const pool = $derived(view === 'right' ? right : view === 'out' ? out : releases);
	const filtered = $derived(
		filter.trim()
			? pool.filter((r) => r.release_title.toLowerCase().includes(filter.trim().toLowerCase()))
			: pool
	);
	const hiddenOut = $derived(
		view === 'all' && !allOut && !filter.trim()
			? Math.max(0, filtered.filter(isRejected).length - RULED_OUT_SHOWN)
			: 0
	);
	const visible = $derived(
		hiddenOut
			? [
					...filtered.filter((r) => !isRejected(r)),
					...filtered.filter(isRejected).slice(0, RULED_OUT_SHOWN)
				]
			: filtered
	);

	$effect.pre(() => {
		if (best && open.size === 0) open = new Set([best.id]);
	});

	function toggle(id: string) {
		open = toggled(open, id);
	}

	function pick(id: string) {
		picked = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked.slice(-1), id];
	}

	function setCompare(on: boolean) {
		compare = on;
		if (on && picked.length < 2) picked = releases.slice(0, 2).map((r) => r.id);
	}
</script>

<div class="head">
	<h2 id="releases-title">Releases</h2>
	<Segmented
		label="Show"
		options={[
			{ value: 'all', label: `All ${releases.length}` },
			{ value: 'right', label: `${rightWord} ${right.length}` },
			{ value: 'out', label: `Ruled out ${out.length}` }
		]}
		bind:value={view}
	/>
	<label class="cmp">
		<span>Compare</span><Switch
			label="Compare two releases"
			checked={compare}
			onchange={setCompare}
		/>
	</label>
</div>
{#if releases.length > 8}
	<input
		class="input find"
		type="search"
		placeholder="Filter by release name"
		aria-label="Filter by release name"
		bind:value={filter}
	/>
{/if}

<div class="scroll">
	<table aria-labelledby="releases-title">
		<thead>
			<tr>
				{#if compare}<th class="c"><span class="sr-only">Compare</span></th>{/if}
				<th class="num">#</th>
				<th>Release</th>
				<th class="score">Score</th>
				<th>What we decided</th>
				<th class="x"><span class="sr-only">Details</span></th>
			</tr>
		</thead>
		<tbody>
			{#each visible as r (r.id)}
				{const d = $derived(decision(r, best, thing, grabbed))}
				{const isOpen = $derived(open.has(r.id))}
				<tr class={{ open: isOpen }}>
					{#if compare}
						<td class="c">
							<input
								type="checkbox"
								class="check-hit"
								aria-label="Compare #{rank.get(r.id)}"
								checked={picked.includes(r.id)}
								onchange={() => pick(r.id)}
							/>
						</td>
					{/if}
					<td class="num">{rank.get(r.id)}</td>
					<td class="name">
						<strong>{r.release_title}</strong>
						<span>
							{[r.indexer_name, r.release_size ? formatBytes(r.release_size) : null]
								.filter(Boolean)
								.join(' · ')}
						</span>
					</td>
					<td class="score"><ScoreBar value={r.score} label="Score of #{rank.get(r.id)}" /></td>
					<td class="why">
						{#if d.lead}<b class={d.tone}>{d.lead}</b>{/if}
						{d.rest}
					</td>
					<td class="x">
						<button
							class="icon-btn"
							aria-expanded={isOpen}
							aria-label={isOpen ? 'Hide how it scored' : 'Show how it scored'}
							onclick={() => toggle(r.id)}
						>
							<ChevronDown size={18} aria-hidden="true" />
						</button>
					</td>
				</tr>
				{#if isOpen}
					<tr class="exp-row">
						<td colspan={compare ? 6 : 5}><ReleaseExpanded release={r} {thing} {learned} /></td>
					</tr>
				{/if}
			{/each}
		</tbody>
	</table>
</div>
{#if !visible.length}
	<p class="muted none">No releases {filter.trim() ? 'match that filter' : 'here'}.</p>
{/if}
{#if hiddenOut}
	<button class="btn btn-quiet btn-sm more" onclick={() => (allOut = true)}>
		Show {hiddenOut} more ruled out
	</button>
{/if}

<style>
	.head {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
		margin-bottom: 12px;
	}
	h2 {
		font-size: var(--fs-md);
		font-weight: 700;
		margin-right: auto;
	}
	.cmp {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.find {
		width: min(100%, 360px);
		margin-bottom: 12px;
	}
	.scroll {
		overflow-x: auto;
	}
	table {
		width: 100%;
		min-width: 640px;
		border-collapse: collapse;
	}
	th {
		text-align: left;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-lo);
		padding: 8px 8px 8px 0;
		border-bottom: 1px solid var(--line-soft);
	}
	td {
		padding: 12px 8px 12px 0;
		vertical-align: middle;
		border-bottom: 1px solid var(--line-soft);
	}
	tr.open td {
		border-bottom: 0;
	}
	.exp-row td {
		padding-top: 0;
	}
	.num {
		width: 28px;
		color: var(--text-lo);
		font-variant-numeric: tabular-nums;
	}
	.c {
		width: 44px;
	}
	.name {
		max-width: 360px;
	}
	.name strong {
		display: block;
		font-weight: 650;
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.name span {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.score {
		width: 150px;
	}
	.why {
		font-size: var(--fs-sm);
		color: var(--text-md);
		min-width: 180px;
	}
	.why .ok {
		color: var(--ok);
	}
	.why .bad {
		color: var(--err);
	}
	.x {
		width: 44px;
	}
	.x button :global(svg) {
		transition: transform 0.15s;
	}
	.x button[aria-expanded='true'] :global(svg) {
		transform: rotate(180deg);
	}
	.none {
		padding: 16px 0;
	}
	.more {
		margin-top: 8px;
		color: var(--action);
	}
</style>
