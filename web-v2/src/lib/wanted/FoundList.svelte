<script lang="ts">
	import { BulkBar, Confirm, ScoreBar, Segmented } from '@koblibs/ui';
	import type { WatchMatch } from '#lib/api/wanted.js';
	import { toTone } from '#lib/ui/tone.js';
	import { toggled } from '#lib/ui/sets.js';
	import Card from './Card.svelte';
	import { searchLogHref } from './links.js';
	import { MATCH_FILTERS, matchMeta, matchScore, matchVerdict, type MatchFilter } from './match.js';

	let {
		wantId,
		matches,
		more,
		busy,
		filter,
		onfilter,
		onmore,
		onreject,
		onbulk
	}: {
		wantId: string;
		matches: WatchMatch[];
		more: boolean;
		busy: boolean;
		onmore: () => void;
		filter: MatchFilter;
		onfilter: (f: MatchFilter) => void;
		onreject: (m: WatchMatch) => void;
		onbulk: (what: 'reject' | 'delete', ids: string[]) => Promise<void>;
	} = $props();

	let selecting = $state(false);
	let selected = $state(new Set<string>());
	let confirmDelete = $state(false);

	function toggle(id: string) {
		selected = toggled(selected, id);
	}

	function clear() {
		selected = new Set();
		selecting = false;
	}

	async function bulk(what: 'reject' | 'delete') {
		await onbulk(what, [...selected]);
		confirmDelete = false;
		clear();
	}

	const ranked = $derived(
		[...matches].sort(
			(a, b) => b.match_score - a.match_score || Date.parse(b.created_at) - Date.parse(a.created_at)
		)
	);
</script>

<Card>
	<header class="h">
		<h2>What we found</h2>
		<span class="muted">
			{matches.length}{more ? '+' : ''}
			{matches.length === 1 ? 'release' : 'releases'}
		</span>
	</header>
	<Segmented
		label="Show"
		options={MATCH_FILTERS.map(({ value, label }) => ({ value, label }))}
		value={filter}
		onchange={(v) => onfilter(v as MatchFilter)}
	/>
	{#if ranked.length}
		<ol class="found">
			{#each ranked as m, i (m.id)}
				{const v = $derived(matchVerdict(m))}
				<li class={{ picked: selected.has(m.id) }}>
					{#if selecting}
						<label class="check-hit">
							<input
								type="checkbox"
								checked={selected.has(m.id)}
								onchange={() => toggle(m.id)}
								aria-label="Select {m.release_title}"
							/>
						</label>
					{:else}
						<span class="rank muted">{i + 1}</span>
					{/if}
					<div class="txt">
						<p class="name">{m.release_title}</p>
						<p class="muted meta">{matchMeta(m)}</p>
						<p class="verdict" data-tone={toTone(v.tone)}>{v.text}</p>
					</div>
					<div class="side">
						<ScoreBar value={matchScore(m)} />
						{#if !m.rejected}
							<button
								class="btn btn-ghost btn-sm"
								type="button"
								disabled={busy}
								onclick={() => onreject(m)}
							>
								Not it
							</button>
						{/if}
					</div>
				</li>
			{/each}
		</ol>
	{:else}
		<p class="muted">
			Nothing found yet. Every release we see for this shows up here with why we took it or not.
		</p>
	{/if}
	<div class="actions">
		{#if more}<button class="link" type="button" disabled={busy} onclick={onmore}>
				Show more
			</button>{/if}
		<a class="link" href={searchLogHref(wantId)}>See every search and its scoring</a>
		{#if ranked.length && !selecting}
			<button class="btn btn-ghost btn-sm end" type="button" onclick={() => (selecting = true)}>
				Select
			</button>
		{:else if selecting && !selected.size}
			<button class="btn btn-ghost btn-sm end" type="button" onclick={clear}>Done</button>
		{/if}
	</div>
	{#if selecting && selected.size}
		<BulkBar label="Selected releases" count="{selected.size} selected" onClear={clear}>
			{#snippet actions()}
				<button class="btn btn-quiet" type="button" disabled={busy} onclick={() => bulk('reject')}>
					Not it
				</button>
			{/snippet}
			{#snippet more()}
				<button role="menuitem" type="button" class="danger" onclick={() => (confirmDelete = true)}>
					Delete from history
				</button>
			{/snippet}
		</BulkBar>
	{/if}
</Card>

{#if confirmDelete}
	<Confirm
		title="Delete {selected.size} from history?"
		message="They disappear from this list and from the search history for this want."
		onConfirm={() => bulk('delete')}
		onCancel={() => (confirmDelete = false)}
	/>
{/if}

<style>
	.h {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: var(--s3);
	}
	h2 {
		font-size: var(--fs-md);
	}
	.h span {
		font-size: var(--fs-sm);
	}
	.found {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		display: grid;
		grid-template-columns: 24px minmax(0, 1fr) 140px;
		gap: var(--s3);
		padding: var(--s3) 0;
		border-top: 1px solid var(--line-soft);
	}
	li:first-child {
		border-top: 0;
	}
	li.picked {
		background: color-mix(in srgb, var(--action) 8%, transparent);
	}
	li .check-hit {
		margin: -10px -10px 0;
	}
	.rank {
		font-size: var(--fs-sm);
		padding-top: 2px;
	}
	.name {
		font-weight: 600;
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.meta {
		font-size: var(--fs-xs);
	}
	.verdict {
		margin-top: 4px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.verdict[data-tone='ok'] {
		color: var(--ok);
	}
	.verdict[data-tone='warn'] {
		color: var(--warn);
	}
	.verdict[data-tone='bad'] {
		color: var(--err);
	}
	.side {
		display: grid;
		gap: var(--s2);
		align-content: start;
		justify-items: end;
	}
	.side > :global(*:first-child) {
		width: 100%;
	}
	@media (max-width: 720px) {
		li {
			grid-template-columns: minmax(0, 1fr);
		}
		.rank {
			display: none;
		}
		.side {
			grid-template-columns: 1fr auto;
			align-items: center;
		}
	}
</style>
