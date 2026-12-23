<script lang="ts">
	import Ellipsis from '@lucide/svelte/icons/ellipsis';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { EmptyState, InfiniteScroll, Menu, Segmented, StatTile, toasts } from '@koblibs/ui';
	import { listStreams, STREAMS_STREAM, type StreamSource } from '#lib/api/streams.js';
	import type { StreamPlay } from '#lib/api/types.js';
	import { dayLabel } from '#lib/downloads/rows.js';
	import { link } from '#lib/shell/link.js';
	import { subscribe } from '#lib/state/events.svelte.js';
	import StreamRow from '#lib/streaming/StreamRow.svelte';
	import { applyPlay, playFrom, streamStats } from '#lib/streaming/streams.js';

	let { data } = $props();

	let items = $state<StreamPlay[]>([]);
	let next = $state<string | undefined>();
	let loading = $state(false);
	$effect.pre(() => {
		items = data.page?.items ?? [];
		next = data.page?.next;
	});

	const OUTCOMES = [
		{ value: '', label: 'All' },
		{ value: 'played', label: 'Played' },
		{ value: 'failed', label: "Couldn't play" }
	];
	const SOURCES = [
		{ value: '', label: 'Everywhere' },
		{ value: 'debrid', label: 'Real-Debrid' },
		{ value: 'usenet', label: 'Usenet' },
		{ value: 'torrent', label: 'Torrents' }
	];
	const LOG = link('/troubleshoot/streaming');

	const numbers = $derived(streamStats(items, new Date()));
	const groups = $derived.by(() => {
		const out: { label: string; items: StreamPlay[] }[] = [];
		for (const s of items) {
			const label = dayLabel(s.played_at.at(-1) ?? s.played_at[0], new Date());
			const last = out.at(-1);
			if (last?.label === label) last.items.push(s);
			else out.push({ label, items: [s] });
		}
		return out;
	});

	function setFilter(patch: { outcome?: string; source?: string }) {
		const f = { outcome: data.outcome, source: data.source, ...patch };
		void goto(link('/streaming', f), { replace: true, reset: false });
	}

	async function more() {
		if (!next || loading) return;
		loading = true;
		try {
			const page = await listStreams({
				before: next,
				outcome: (data.outcome || undefined) as 'played' | 'failed' | undefined,
				source: (data.source || undefined) as StreamSource | undefined,
				limit: 50
			});
			const have = new Set(items.map((s) => s.id));
			items = [...items, ...page.items.filter((s) => !have.has(s.id))];
			next = page.next;
		} catch (e) {
			toasts.error("Couldn't load older plays", e);
		} finally {
			loading = false;
		}
	}

	onMount(() => {
		if (!data.page) return;
		return subscribe(STREAMS_STREAM, (d) => {
			const ev = playFrom(d);
			if (!ev) return;
			const pass =
				(!data.outcome || ev.play.outcome === data.outcome) &&
				(!data.source || ev.play.source.toLowerCase().includes(data.source));
			items = applyPlay(items, ev.play, ev.created && pass);
		});
	});

	let menuOpen = $state(false);
</script>

<svelte:head><title>Streaming · kobload</title></svelte:head>

<div class="page">
	<header class="page-head head">
		<div>
			<h1>Streaming</h1>
			<p class="muted">
				What Kobbler played straight from Real-Debrid or usenet, without downloading. One row per
				thing played; nothing here is stored as a file.
			</p>
		</div>
		<span class="anchor">
			<button
				type="button"
				class="icon-btn ringed"
				aria-label="More for streaming"
				aria-haspopup="menu"
				aria-expanded={menuOpen}
				onclick={() => (menuOpen = !menuOpen)}
			>
				<Ellipsis size={20} />
			</button>
			<Menu
				open={menuOpen}
				onClose={() => (menuOpen = false)}
				label="Streaming actions"
				width="260px"
			>
				<a role="menuitem" href={LOG} onclick={() => (menuOpen = false)}>
					Every option tried (streaming log)
				</a>
			</Menu>
		</span>
	</header>

	{#if !data.page}
		<EmptyState
			title="Not recorded on this server yet"
			detail="This kobload doesn't keep a play history yet. The streaming log in Troubleshoot shows recent attempts while its recording is on."
		>
			<a class="btn btn-quiet" href={LOG}>Open the streaming log</a>
		</EmptyState>
	{:else}
		<div class="numbers">
			{#each numbers as n (n.label)}<StatTile value={n.value} label={n.label} />{/each}
		</div>

		<div class="filters">
			<Segmented
				label="Outcome"
				options={OUTCOMES}
				value={data.outcome}
				onchange={(v) => setFilter({ outcome: v })}
			/>
			<Segmented
				label="Source"
				options={SOURCES}
				value={data.source}
				onchange={(v) => setFilter({ source: v })}
			/>
		</div>

		{#if !items.length}
			<EmptyState
				title={data.outcome || data.source ? 'Nothing matches' : 'Nothing played yet'}
				detail="When Kobbler plays something without downloading it, it shows up here."
			/>
		{:else}
			<section class="card" aria-label="Plays">
				{#each groups as g (g.label)}
					<h2 class="day">{g.label}</h2>
					{#each g.items as item (item.id)}<StreamRow {item} />{/each}
				{/each}
			</section>
			<InfiniteScroll hasMore={!!next} {loading} onLoadMore={more} />
			<p class="foot">
				Kept for 90 days. The full log of every option tried is in <a href={LOG}>
					Troubleshoot, Streaming log
				</a>.
			</p>
		{/if}
	{/if}
</div>

<style>
	.head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 16px;
	}
	.head h1 {
		margin: 0;
	}
	.head p {
		margin: 6px 0 0;
	}
	.anchor {
		position: relative;
	}
	.numbers {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
		gap: 16px;
		margin: 24px 0 20px;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		margin-bottom: 16px;
	}
	.filters > :global(*) {
		max-width: 100%;
		overflow-x: auto;
	}
	.card {
		padding: 8px 20px 12px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
	}
	.day {
		margin: 18px 0 6px;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	.day + :global(.row) {
		border-top: 0;
	}
	.foot {
		margin: 18px 0;
		text-align: center;
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.foot a {
		color: var(--action);
	}
	@media (max-width: 720px) {
		.numbers {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 10px;
		}
		.card {
			padding: 4px 14px 8px;
		}
	}
</style>
