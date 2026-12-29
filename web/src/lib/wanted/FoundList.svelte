<script lang="ts">
	import { BulkBar, Confirm, ScoreBar, Segmented } from '@koblibs/ui';
	import { route } from '#lib/shell/link.js';
	import { toTone } from '#lib/ui/tone.js';
	import { toggled } from '#lib/ui/sets.js';
	import Card from './Card.svelte';
	import { searchLogHref } from './links.js';
	import {
		MATCH_FILTERS,
		matchHow,
		matchMeta,
		matchScore,
		matchVerdict,
		type MatchFilter
	} from './match.js';
	import type { MatchList } from './matches.svelte.js';

	let {
		wantId,
		list
	}: {
		/** Left out to list what was found for every want, newest first. */
		wantId?: string;
		list: MatchList;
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
		await list.bulk(what, [...selected]);
		confirmDelete = false;
		clear();
	}

	const ranked = $derived(
		wantId
			? [...list.items].sort(
					(a, b) =>
						b.match_score - a.match_score || Date.parse(b.created_at) - Date.parse(a.created_at)
				)
			: list.items
	);
</script>

<Card>
	<header class="h">
		<h2>What we found</h2>
		<span class="muted">
			{list.items.length}{list.next ? '+' : ''}
			{list.items.length === 1 ? 'release' : 'releases'}
		</span>
	</header>
	<div class="filter">
		<Segmented
			label="Show"
			options={MATCH_FILTERS.map(({ value, label }) => ({ value, label }))}
			value={list.filter}
			onchange={(v) => list.setFilter(v as MatchFilter)}
		/>
	</div>
	{#if ranked.length}
		<ol class="found">
			{#each ranked as m, i (m.id)}
				{const v = $derived(matchVerdict(m))}
				<li class={{ picked: selected.has(m.id), plain: !wantId && !selecting }}>
					{#if selecting}
						<label class="check-hit">
							<input
								type="checkbox"
								checked={selected.has(m.id)}
								onchange={() => toggle(m.id)}
								aria-label="Select {m.release_title}"
							/>
						</label>
					{:else if wantId}
						<span class="rank muted">{i + 1}</span>
					{/if}
					<div class="txt">
						{#if !wantId && m.watch_pattern_id}
							<a class="for" href={route('/wanted/[id]', { id: m.watch_pattern_id })}>
								{m.want_title ?? 'A wanted item'}
							</a>
						{/if}
						<p class="name">{m.release_title}</p>
						<p class="muted meta">{[matchMeta(m), matchHow(m)].filter(Boolean).join(' · ')}</p>
						<p class="verdict" data-tone={toTone(v.tone)}>
							{v.text}
							{#if !wantId && m.download_id}
								<a href={route('/downloads/[id]', { id: m.download_id })}>See the download</a>
							{/if}
						</p>
					</div>
					<div class="side">
						<ScoreBar value={matchScore(m)} />
						{#if !m.rejected}
							<button
								class="btn btn-ghost btn-sm"
								type="button"
								disabled={list.busy}
								onclick={() => list.reject(m)}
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
			{list.filter !== 'all' || list.search.trim()
				? 'Nothing like that.'
				: 'Nothing found yet. Every release we see for a want shows up here with why we took it or not.'}
		</p>
	{/if}
	<div class="actions">
		{#if list.next}<button class="link" type="button" disabled={list.busy} onclick={list.more}>
				Show more
			</button>{/if}
		{#if wantId}
			<a class="link" href={searchLogHref(wantId)}>See every search and its scoring</a>
		{/if}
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
				<button
					class="btn btn-quiet"
					type="button"
					disabled={list.busy}
					onclick={() => bulk('reject')}
				>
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
	.filter > :global(*) {
		border-radius: var(--r3);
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
	li.plain {
		grid-template-columns: minmax(0, 1fr) 140px;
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
	.for,
	.verdict a {
		color: var(--action);
		font-size: var(--fs-sm);
		font-weight: 600;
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
		li,
		li.plain {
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
