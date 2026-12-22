<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { Confirm, EmptyState, InfiniteScroll, Segmented, StatusPill, toasts } from '@koblibs/ui';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import SearchIcon from '@lucide/svelte/icons/search';
	import {
		clearSessions,
		deleteSession,
		listSessions,
		type LogSettings,
		type SessionListItem
	} from '#lib/api/logs.js';
	import { link, route } from '#lib/shell/link.js';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import Recording from './Recording.svelte';
	import { RETENTION } from './retention.js';
	import {
		clearScope,
		formatMs,
		matchesOutcome,
		matchesText,
		OUTCOMES,
		outcomePill,
		REASONS,
		sessionSummary,
		sessionTitle,
		triggerLabel,
		triggersFor,
		type OutcomeFilter,
		type Reason
	} from './sessions.js';
	import { when } from './time.js';
	import ToolHead from './ToolHead.svelte';

	let {
		feeds = false,
		logging,
		initial
	}: {
		/** The "New releases from sites" log: feed syncs only, no reason filter. */
		feeds?: boolean;
		logging: LogSettings;
		initial: { reason: Reason; outcome: OutcomeFilter; q: string; want?: string };
	} = $props();

	const PAGE = 50;

	let reason = $state<Reason>(untrack(() => (feeds ? 'feeds' : initial.reason)));
	let outcome = $state<OutcomeFilter>(untrack(() => initial.outcome));
	let q = $state(untrack(() => initial.q));
	let want = $state(untrack(() => initial.want));
	let items = $state.raw<SessionListItem[]>([]);
	let loading = $state(false);
	let hasMore = $state(true);
	let error = $state('');
	let clearing = $state(false);
	let seq = 0;

	const shown = $derived(items.filter((s) => matchesOutcome(s, outcome) && matchesText(s, q)));
	const recordKey = $derived<keyof LogSettings>(
		feeds ? 'feed_logging_enabled' : 'search_logging_enabled'
	);
	const recordingOn = $derived(logging[recordKey]);

	function query(offset: number) {
		return {
			trigger_type: reason === 'any' ? undefined : triggersFor(reason).join(','),
			is_test: reason === 'any' || reason === 'tests' ? undefined : false,
			watch_pattern_id: want,
			limit: PAGE,
			offset
		};
	}

	async function load(reset: boolean) {
		const mine = ++seq;
		if (!reset && loading) return;
		loading = true;
		error = '';
		try {
			const page = await listSessions(query(reset ? 0 : items.length));
			if (mine !== seq) return;
			items = reset ? page : [...items, ...page];
			hasMore = page.length >= PAGE;
		} catch (e) {
			if (mine === seq) error = e instanceof Error ? e.message : "Couldn't load the log.";
		} finally {
			if (mine === seq) loading = false;
		}
	}

	function syncUrl() {
		const url = new URL(location.href);
		const set = (k: string, v: string | undefined, dflt: string) =>
			v && v !== dflt ? url.searchParams.set(k, v) : url.searchParams.delete(k);
		if (!feeds) set('reason', reason, 'any');
		set('outcome', outcome, 'all');
		set('q', q.trim(), '');
		set('want', want, '');
		history.replaceState(history.state, '', url);
	}

	function changed() {
		syncUrl();
		void load(true);
	}

	onMount(() => {
		void load(true);
	});

	async function clearWant(id: string) {
		let all: SessionListItem[] = [];
		for (let offset = 0; ; offset += 200) {
			const page = await listSessions({ watch_pattern_id: id, limit: 200, offset });
			all = all.concat(page);
			if (page.length < 200) break;
		}
		for (const s of all) await deleteSession(s.id);
		return all.length;
	}

	async function clearAll() {
		const n = want
			? await clearWant(want)
			: (await clearSessions(triggersFor(feeds ? 'feeds' : reason).join(','))).deleted;
		clearing = false;
		toasts.show(n === 1 ? 'Cleared 1 entry.' : `Cleared ${n} entries.`);
		await load(true);
	}

	const title = $derived(feeds ? 'New releases from sites' : 'Search log');
	const wantName = $derived(want && items[0] ? sessionTitle(items[0]) : undefined);
</script>

<div class="page">
	<ToolHead
		back={link('/troubleshoot')}
		{title}
		sub={feeds
			? 'What each site sent us when it checked for new releases, and whether any of it matched something you want.'
			: 'Every search kobload ran, what it saw and what it decided. Click one for the full scoring.'}
	>
		{#snippet actions()}
			<Recording settings={logging} only={recordKey} />
			<MoreMenu ringed label="Log actions">
				{#snippet children(close)}
					<button role="menuitem" onclick={() => (close(), load(true))}>Refresh</button>
					<hr />
					<button role="menuitem" class="danger" onclick={() => (close(), (clearing = true))}>
						{want ? "Clear this want's searches…" : 'Clear all…'}
					</button>
				{/snippet}
			</MoreMenu>
		{/snippet}
	</ToolHead>

	<div class="filters">
		<Segmented label="Outcome" options={[...OUTCOMES]} bind:value={outcome} onchange={changed} />
		{#if !feeds}
			<Segmented
				label="Reason"
				options={REASONS.filter((r) => r.value !== 'feeds' || !want)}
				bind:value={reason}
				onchange={changed}
			/>
		{/if}
	</div>
	<div class="list-tools">
		<label class="list-search">
			<SearchIcon size={18} aria-hidden="true" />
			<span class="sr-only">Title or release</span>
			<input
				class="input"
				type="search"
				placeholder={feeds ? 'Site or release' : 'Title or release'}
				bind:value={q}
				oninput={syncUrl}
			/>
		</label>
	</div>

	{#if want}
		<div class="banner" role="status">
			<span>Showing only the searches for {wantName ?? 'one want'}.</span>
			<button class="btn btn-quiet btn-sm" onclick={() => ((want = undefined), changed())}>
				Show every search
			</button>
		</div>
	{/if}

	{#if error}
		<p class="err" role="alert">{error}</p>
	{/if}

	{#if shown.length}
		<ul class="rows">
			{#each shown as s (s.id)}
				{const p = $derived(outcomePill(s))}
				<li>
					<a href={route('/troubleshoot/searches/[id]', { id: s.id })}>
						<span class="tag">{s.is_test ? 'Test' : triggerLabel(s.trigger_type)}</span>
						<span class="main">
							<strong>
								{s.is_test && s.search_queries?.[0]
									? `Score: ${s.search_queries[0]}`
									: sessionTitle(s)}
							</strong>
							<span class="sub">{sessionSummary(s)}</span>
						</span>
						<span class="when">
							<span>{when(s.started_at)}</span>
							<span>{formatMs(s.duration_ms)}</span>
						</span>
						<StatusPill {...p} />
						<ChevronRight size={18} aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	{:else if !loading}
		<EmptyState
			title={items.length ? 'Nothing matches these filters' : 'Nothing logged'}
			detail={items.length
				? 'Try another outcome or reason.'
				: recordingOn
					? 'Nothing has been logged yet.'
					: 'Recording is off. Turn it on above while you chase a problem.'}
		/>
	{/if}

	<InfiniteScroll {hasMore} {loading} onLoadMore={() => load(false)} />

	<p class="foot">Recording is {recordingOn ? 'on' : 'off'}. {RETENTION.searches}</p>
</div>

{#if clearing}
	<Confirm
		title={want
			? "Clear this want's searches?"
			: feeds
				? 'Clear what sites sent?'
				: 'Clear the search log?'}
		message={clearScope({ reason, want, feeds })}
		confirmLabel="Clear"
		onConfirm={clearAll}
		onCancel={() => (clearing = false)}
	/>
{/if}

<style>
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-bottom: 12px;
	}
	.list-tools {
		margin-bottom: 20px;
	}
	.banner {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 8px;
		padding: 10px 16px;
		margin-bottom: 16px;
		border-radius: var(--r2);
		background: var(--elev2);
	}
	.rows {
		list-style: none;
		padding: 0;
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		border-radius: var(--r3);
		padding: 4px 20px;
	}
	.rows li + li {
		border-top: 1px solid var(--line-soft);
	}
	.rows a {
		display: grid;
		grid-template-columns: 96px minmax(0, 1fr) auto auto 18px;
		align-items: center;
		gap: 16px;
		padding: 14px 0;
		color: var(--text-hi);
	}
	.rows a:hover strong {
		text-decoration: underline;
	}
	.tag {
		font-size: var(--fs-xs);
		font-weight: 600;
		color: var(--text-md);
		background: var(--elev3);
		border-radius: var(--r1);
		padding: 6px 8px;
		text-align: center;
	}
	.main {
		display: grid;
		min-width: 0;
	}
	strong {
		font-weight: 650;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sub {
		font-size: var(--fs-sm);
		color: var(--text-lo);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.when {
		display: grid;
		text-align: right;
		font-size: var(--fs-xs);
		color: var(--text-lo);
		font-variant-numeric: tabular-nums;
	}
	.rows a > :global(svg) {
		color: var(--text-lo);
	}
	.err {
		color: var(--err);
		margin-bottom: 12px;
	}
	.foot {
		text-align: center;
		color: var(--text-lo);
		font-size: var(--fs-sm);
		margin-top: 24px;
	}
	@media (max-width: 720px) {
		.rows {
			padding: 4px 14px;
		}
		.rows a {
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 6px 12px;
		}
		.tag,
		.when,
		.rows a > :global(svg) {
			display: none;
		}
		.rows a > :global(.pill) {
			grid-column: 1;
			justify-self: start;
		}
	}
</style>
