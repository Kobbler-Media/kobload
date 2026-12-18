<script lang="ts">
	import Ellipsis from '@lucide/svelte/icons/ellipsis';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import {
		AdvancedBlock,
		BulkBar,
		EmptyState,
		InfiniteScroll,
		Menu,
		ScrollToTop,
		Segmented,
		toasts
	} from '@koblibs/ui';
	import { DOWNLOADS_STREAM, listDownloads, reingest } from '#lib/api/downloads.js';
	import type { DownloadListItem, DownloadView, Kind } from '#lib/api/types.js';
	import DownloadRow from '#lib/downloads/DownloadRow.svelte';
	import { KIND_OPTIONS, STATUSES, VIEW_OPTIONS, type Filters } from '#lib/downloads/filters.js';
	import PauseMenu from '#lib/downloads/PauseMenu.svelte';
	import { pausing } from '#lib/downloads/pausing.svelte.js';
	import RemoveDialog from '#lib/downloads/RemoveDialog.svelte';
	import {
		applyEvent,
		dayGroups,
		dayLabel,
		dayOf,
		isActive,
		isEnriched,
		isStreamEvent,
		keep
	} from '#lib/downloads/rows.js';
	import { link } from '#lib/shell/link.js';
	import { subscribe } from '#lib/state/events.svelte.js';

	let { data } = $props();

	let items = $state<DownloadListItem[]>([]);
	let cursor = $state<string | null>(null);
	let loading = $state(false);
	let query = $state('');
	const pass = (d: DownloadListItem) =>
		keep(d, data.filters.view, data.filters.kind) &&
		(!data.filters.day || dayOf(d) === data.filters.day) &&
		(!data.filters.status || d.status === data.filters.status);
	$effect.pre(() => {
		items = data.page.items.filter(pass);
		cursor = data.page.next_cursor;
		query = data.filters.q;
	});

	const f = $derived(data.filters);
	const shown = $derived(items.filter(pass));
	const groups = $derived(dayGroups(shown, new Date()));
	// An older API sends no kinds, so a kind filter would hide nothing.
	const kinds = $derived(!!f.kind || items.some((d) => d.kind));
	const finished = $derived(items.filter((d) => !isActive(d)));
	// Past the chosen day there is nothing more to find for it.
	const hasMore = $derived(
		!!cursor && !(f.day && items.length > 0 && dayOf(items[items.length - 1]) < f.day)
	);

	function setFilter(patch: Partial<Filters>) {
		const next = { ...data.filters, ...patch };
		void goto(
			link('/downloads', {
				view: next.view,
				kind: next.kind,
				q: next.q,
				day: next.day,
				status: next.status
			}),
			{ replace: true, reset: false }
		);
	}

	let searchTimer: ReturnType<typeof setTimeout> | undefined;
	function onSearch() {
		clearTimeout(searchTimer);
		searchTimer = setTimeout(() => setFilter({ q: query.trim() }), 300);
	}

	async function more() {
		if (!cursor || loading) return;
		loading = true;
		try {
			const page = await listDownloads({
				view: (f.view || undefined) as DownloadView | undefined,
				kind: (f.kind || undefined) as Kind | undefined,
				status: f.status || undefined,
				search: f.q || undefined,
				cursor,
				limit: 50
			});
			const have = new Set(items.map((d) => d.id));
			items = [...items, ...page.items.filter((d) => !have.has(d.id))];
			cursor = page.next_cursor;
		} catch (e) {
			toasts.error("Couldn't load older downloads", e);
		} finally {
			loading = false;
		}
	}

	onMount(() => {
		void pausing.refresh();
		return subscribe(DOWNLOADS_STREAM, (ev) => {
			if (isStreamEvent(ev)) items = applyEvent(items, ev, pass);
		});
	});

	// Selection
	let selecting = $state(false);
	let sel = $state<string[]>([]);
	const chosen = $derived(items.filter((d) => sel.includes(d.id)));
	function toggle(id: string) {
		selecting = true;
		sel = sel.includes(id) ? sel.filter((x) => x !== id) : [...sel, id];
	}
	function stopSelecting() {
		selecting = false;
		sel = [];
	}

	let menuOpen = $state(false);
	let removing = $state<{
		items: DownloadListItem[];
		mode: 'remove' | 'clear';
		cancel: boolean;
	} | null>(null);
	let busy = $state(false);

	async function sendAgain() {
		busy = true;
		let ok = 0;
		for (const d of chosen) {
			try {
				if ((await reingest(d.id)).success) ok++;
			} catch {
				// Counted below as not sent.
			}
		}
		busy = false;
		if (ok === chosen.length) toasts.show(`Sent ${ok} to Kobbler again`);
		else
			toasts.error(
				`Sent ${ok} of ${chosen.length} to Kobbler again`,
				new Error('Kobbler refused or did not answer for the rest.')
			);
	}

	function exportList() {
		menuOpen = false;
		const blob = new Blob([JSON.stringify(shown, null, 2)], { type: 'application/json' });
		const a = document.createElement('a');
		a.href = URL.createObjectURL(blob);
		a.download = `kobload-downloads-${new Date().toISOString().slice(0, 10)}.json`;
		a.click();
		URL.revokeObjectURL(a.href);
	}

	function removed(n: number, mode: 'remove' | 'clear') {
		const ids = new Set(removing?.items.map((d) => d.id));
		items = mode === 'clear' ? items.filter(isActive) : items.filter((d) => !ids.has(d.id));
		removing = null;
		stopSelecting();
		toasts.show(
			mode === 'clear'
				? `Cleared ${n} finished download${n === 1 ? '' : 's'}`
				: `Removed ${n} download${n === 1 ? '' : 's'}`
		);
	}
</script>

<svelte:head><title>Downloads · kobload</title></svelte:head>

<div class="page">
	<header class="page-head head">
		<div>
			<h1>Downloads</h1>
			<p class="muted">
				Everything kobload fetched, newest first. Click one to see its whole story.
			</p>
		</div>
		<div class="actions">
			<PauseMenu />
			{#if finished.length}
				<button
					type="button"
					class="btn btn-quiet"
					onclick={() => (removing = { items, mode: 'clear', cancel: false })}
				>
					Clear finished
				</button>
			{/if}
			<span class="anchor">
				<button
					type="button"
					class="icon-btn ringed"
					aria-label="More for downloads"
					aria-haspopup="menu"
					aria-expanded={menuOpen}
					onclick={() => (menuOpen = !menuOpen)}
				>
					<Ellipsis size={20} />
				</button>
				<Menu
					open={menuOpen}
					onClose={() => (menuOpen = false)}
					label="Downloads actions"
					width="240px"
				>
					<button
						type="button"
						role="menuitem"
						onclick={() => ((menuOpen = false), (selecting = true))}
					>
						Select downloads
					</button>
					<button type="button" role="menuitem" disabled={!shown.length} onclick={exportList}>
						Export this list
					</button>
				</Menu>
			</span>
		</div>
	</header>

	<div class="filters">
		<Segmented
			label="Show"
			options={VIEW_OPTIONS}
			value={f.view}
			onchange={(v) => setFilter({ view: v as Filters['view'] })}
		/>
		{#if kinds}
			<Segmented
				label="Kind"
				options={KIND_OPTIONS}
				value={f.kind}
				onchange={(v) => setFilter({ kind: v as Filters['kind'] })}
			/>
		{/if}
		<label class="list-search">
			<SearchIcon size={18} aria-hidden="true" />
			<span class="sr-only">Search downloads</span>
			<input
				class="input"
				type="search"
				placeholder="Search downloads"
				bind:value={query}
				oninput={onSearch}
			/>
		</label>
	</div>

	<AdvancedBlock title="Exact state">
		<label class="state">
			<span>Only downloads that are</span>
			<select
				class="select"
				value={f.status}
				onchange={(e) => setFilter({ status: e.currentTarget.value })}
			>
				<option value="">in any state</option>
				{#each STATUSES as s (s)}<option value={s}>{s.replace(/_/g, ' ')}</option>{/each}
			</select>
		</label>
	</AdvancedBlock>

	{#if f.day}
		<p class="dayfilter">
			Only {dayLabel(f.day + 'T12:00:00', new Date())}.
			<button type="button" class="linkish" onclick={() => setFilter({ day: '' })}>
				Show every day
			</button>
		</p>
	{/if}

	{#if !shown.length && !hasMore}
		<EmptyState
			title={f.view || f.kind || f.q || f.day || f.status ? 'Nothing matches' : 'No downloads yet'}
			detail={f.view || f.kind || f.q || f.day || f.status
				? 'Try another filter or search.'
				: 'When Kobbler asks for something, or you grab a release, it shows up here.'}
		/>
	{:else}
		<section class="card" aria-label="Downloads">
			{#each groups as g (g.label)}
				<h2 class="day">{g.label}</h2>
				{#each g.items as item (item.id)}
					<DownloadRow {item} {selecting} selected={sel.includes(item.id)} onselect={toggle} />
				{/each}
			{/each}
		</section>
		<InfiniteScroll {hasMore} {loading} onLoadMore={more} />
		{#if loading}<p class="foot">Loading older downloads…</p>{:else if !hasMore}<p class="foot">
				That's everything{f.day ? ' for that day' : ''}.
			</p>{:else}<p class="foot">Older downloads load as you scroll.</p>{/if}
	{/if}

	{#if selecting}
		<BulkBar
			label="Selected downloads"
			count={sel.length ? `${sel.length} selected` : 'Pick downloads'}
			detail={items.some(isEnriched) ? undefined : 'Tap rows to pick them'}
			onClear={stopSelecting}
		>
			{#snippet actions()}
				<button
					type="button"
					class="btn btn-primary"
					disabled={!sel.length || busy}
					onclick={sendAgain}
				>
					Send to Kobbler again
				</button>
				<button
					type="button"
					class="btn btn-quiet"
					disabled={!sel.length || busy}
					onclick={() => (removing = { items: chosen, mode: 'remove', cancel: false })}
				>
					Remove
				</button>
			{/snippet}
			{#snippet more()}
				<button
					type="button"
					role="menuitem"
					class="danger"
					disabled={!sel.length || busy}
					onclick={() => (removing = { items: chosen, mode: 'remove', cancel: true })}
				>
					Remove and cancel in the download app
					<span class="hint">Stops anything still downloading</span>
				</button>
			{/snippet}
		</BulkBar>
	{/if}
	<ScrollToTop />
</div>

{#if removing}
	<RemoveDialog
		items={removing.items}
		mode={removing.mode}
		cancel={removing.cancel}
		onDone={(n) => removed(n, removing!.mode)}
		onClose={() => (removing = null)}
	/>
{/if}

<style>
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 16px;
	}
	.head h1 {
		margin: 0;
	}
	.head p {
		margin: 6px 0 0;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.anchor {
		position: relative;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		gap: 12px;
		margin: 20px 0 16px;
		min-width: 0;
	}
	.filters > :global(*) {
		max-width: 100%;
		overflow-x: auto;
	}
	.list-search {
		flex: 1 1 220px;
	}
	.state {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
		font-size: var(--fs-sm);
	}
	.dayfilter {
		margin: 0 0 12px;
		color: var(--text-lo);
	}
	.linkish {
		color: var(--action);
		font-weight: 600;
		min-height: var(--hit);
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
	@media (max-width: 720px) {
		.card {
			padding: 4px 14px 8px;
		}
	}
</style>
