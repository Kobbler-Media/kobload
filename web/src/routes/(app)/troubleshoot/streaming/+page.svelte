<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { Confirm, EmptyState, InfiniteScroll, toasts } from '@koblibs/ui';
	import SearchIcon from '@lucide/svelte/icons/search';
	import {
		clearStreamLog,
		listStreamGroups,
		STREAM_ATTEMPTS_STREAM,
		type StreamGroup
	} from '#lib/api/streamlog.js';
	import { link } from '#lib/shell/link.js';
	import { subscribe } from '#lib/state/events.svelte.js';
	import AttemptRow from '#lib/troubleshoot/AttemptRow.svelte';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import Recording from '#lib/troubleshoot/Recording.svelte';
	import { RETENTION } from '#lib/troubleshoot/retention.js';
	import StreamGroupCard from '#lib/troubleshoot/StreamGroupCard.svelte';
	import { applyEvent, groupTime, isStreamEvent } from '#lib/troubleshoot/streamlog.js';
	import ToolHead from '#lib/troubleshoot/ToolHead.svelte';

	let { data } = $props();

	const PAGE = 30;
	let groups = $state.raw<StreamGroup[]>([]);
	let loading = $state(false);
	let hasMore = $state(true);
	let error = $state('');
	let q = $state(untrack(() => data.q));
	let clearing = $state(false);
	let seq = 0;
	let typing: ReturnType<typeof setTimeout> | undefined;
	let reloading: ReturnType<typeof setTimeout> | undefined;

	async function load(reset: boolean) {
		const mine = ++seq;
		if (!reset && loading) return;
		loading = true;
		error = '';
		try {
			const page = await listStreamGroups({
				search: q.trim() || undefined,
				before: reset || !groups.length ? undefined : groupTime(groups[groups.length - 1]),
				limit: PAGE
			});
			if (mine !== seq) return;
			groups = reset ? page : [...groups, ...page];
			hasMore = page.length >= PAGE;
		} catch (e) {
			if (mine === seq) error = e instanceof Error ? e.message : "Couldn't load the streaming log.";
		} finally {
			if (mine === seq) loading = false;
		}
	}

	function onSearch() {
		const url = new URL(location.href);
		if (q.trim()) url.searchParams.set('q', q.trim());
		else url.searchParams.delete('q');
		history.replaceState(history.state, '', url);
		clearTimeout(typing);
		typing = setTimeout(() => load(true), 300);
	}

	onMount(() => {
		void load(true);
		const stop = subscribe(STREAM_ATTEMPTS_STREAM, (d) => {
			if (!isStreamEvent(d)) return;
			const r = applyEvent(groups, d, !!q.trim());
			groups = r.groups;
			if (r.reload) {
				clearTimeout(reloading);
				reloading = setTimeout(() => load(true), 500);
			}
		});
		return () => {
			stop();
			clearTimeout(typing);
			clearTimeout(reloading);
		};
	});

	async function clearAll() {
		const { deleted } = await clearStreamLog();
		clearing = false;
		groups = [];
		hasMore = false;
		toasts.show(`Cleared ${deleted} attempt${deleted === 1 ? '' : 's'}.`);
	}
</script>

<div class="page">
	<ToolHead
		back={link('/troubleshoot')}
		title="Streaming log"
		sub="Every time Kobbler asked to play something: the options we ranked, what we tried for each, and how long it took. Live."
	>
		{#snippet actions()}
			<Recording settings={data.logging} only="debrid_logging_enabled" />
			<MoreMenu ringed label="Streaming log actions">
				{#snippet children(close)}
					<button role="menuitem" onclick={() => (close(), load(true))}>Refresh</button>
					<hr />
					<button role="menuitem" class="danger" onclick={() => (close(), (clearing = true))}>
						Clear all…
					</button>
				{/snippet}
			</MoreMenu>
		{/snippet}
	</ToolHead>

	<div class="list-tools">
		<label class="list-search">
			<SearchIcon size={18} aria-hidden="true" />
			<span class="sr-only">Titles, releases or hashes</span>
			<input
				class="input"
				type="search"
				placeholder="Titles, releases or hashes"
				bind:value={q}
				oninput={onSearch}
			/>
		</label>
	</div>

	{#if error}<p class="err" role="alert">{error}</p>{/if}

	{#if groups.length}
		<div class="list">
			{#each groups as g (g.id)}
				{#if g.search}
					<StreamGroupCard search={g.search} attempts={g.attempts} />
				{:else}
					<div class="lone">
						{#each g.attempts as a (a.id)}<AttemptRow attempt={a} />{/each}
					</div>
				{/if}
			{/each}
		</div>
	{:else if !loading}
		<EmptyState
			title={q.trim() ? 'Nothing matches' : 'Nothing logged'}
			detail={q.trim()
				? 'Try a title, a release name or a hash.'
				: data.logging.debrid_logging_enabled
					? 'Streams show up here as Kobbler plays them.'
					: 'Recording is off. Turn it on above, then play something in Kobbler.'}
		/>
	{/if}

	<InfiniteScroll {hasMore} {loading} onLoadMore={() => load(false)} />
	<p class="foot">
		{RETENTION.streams} The everyday view of what played is on
		<a href={link('/streaming')}>Streaming</a>.
	</p>
</div>

{#if clearing}
	<Confirm
		title="Clear the streaming log?"
		message="This removes every logged stream search and attempt. What Kobbler played stays on the Streaming page."
		confirmLabel="Clear"
		onConfirm={clearAll}
		onCancel={() => (clearing = false)}
	/>
{/if}

<style>
	.list-tools {
		margin-bottom: 20px;
	}
	.list {
		display: grid;
		gap: 16px;
	}
	.lone {
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		border-radius: var(--r3);
		padding: 4px 20px;
	}
	.lone > :global(.att:first-child) {
		border-top: 0;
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
	.foot a {
		color: var(--action);
	}
</style>
