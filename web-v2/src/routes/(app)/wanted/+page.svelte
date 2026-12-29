<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { BulkBar, Confirm, EmptyState, Menu, Segmented, advanced, toasts } from '@koblibs/ui';
	import Ellipsis from '@lucide/svelte/icons/ellipsis';
	import Search from '@lucide/svelte/icons/search';
	import { listReview, type ReviewItem } from '#lib/api/review.js';
	import {
		deleteWants,
		listWanted,
		patchWant,
		WANTED_STREAM,
		type Want,
		type WantEvent
	} from '#lib/api/wanted.js';
	import type { Kind, WantState } from '#lib/api/types.js';
	import { link } from '#lib/shell/link.js';
	import { counts } from '#lib/state/counts.svelte.js';
	import { subscribe } from '#lib/state/events.svelte.js';
	import { withEach } from '#lib/ui/sets.js';
	import ReviewSection from '#lib/wanted/ReviewSection.svelte';
	import WantList from '#lib/wanted/WantList.svelte';
	import {
		applyWantEvent,
		countBy,
		filterWants,
		hasRules,
		KIND_PLURAL,
		STATE_FILTER,
		wantKind,
		wantState
	} from '#lib/wanted/want.js';

	let { data } = $props();

	// svelte-ignore state_referenced_locally
	let wants = $state<Want[]>(data.first.items);
	// svelte-ignore state_referenced_locally
	let review = $state<ReviewItem[]>(data.review);
	// svelte-ignore state_referenced_locally
	let loading = $state(!!data.first.next_cursor);

	let stateF = $state<WantState | 'all'>('all');
	let kindF = $state<Kind | 'all'>('all');
	let sourceF = $state('all');
	let search = $state('');

	let menuOpen = $state(false);
	let selecting = $state(false);
	let selected = $state(new Set<string>());
	let confirmDelete = $state(false);
	let busy = $state(false);

	const focus = $derived(page.url.searchParams.get('review'));
	const profileNames = $derived(new Map(data.profiles.map((p) => [p.id, p.name])));
	const rules = (w: Want) => {
		const id = w.media_want?.quality_profile_id;
		return id && hasRules(w.media_want) ? profileNames.get(id) : undefined;
	};

	const shown = $derived(
		filterWants(wants, { state: stateF, kind: kindF, search, source: sourceF })
	);
	const byState = $derived(countBy(wants, wantState));
	const byKind = $derived(countBy(wants, wantKind));
	const sources = $derived([...new Set(wants.map((w) => w.source_system))].sort());

	const STATE_ORDER: WantState[] = [
		'looking',
		'holding',
		'not_out',
		'downloading',
		'improving',
		'have',
		'paused'
	];
	const KIND_ORDER: Kind[] = [
		'tv',
		'movie',
		'sport',
		'book',
		'audiobook',
		'music',
		'game',
		'software',
		'other'
	];
	const stateOptions = $derived([
		{ value: 'all', label: 'Everything' },
		...STATE_ORDER.filter((s) => byState.get(s) || s === stateF).map((s) => ({
			value: s,
			label: `${STATE_FILTER[s]} ${byState.get(s) ?? 0}`
		}))
	]);
	const kindOptions = $derived([
		{ value: 'all', label: 'Every kind' },
		...KIND_ORDER.filter((k) => byKind.get(k) || k === kindF).map((k) => ({
			value: k,
			label: `${KIND_PLURAL[k]} ${byKind.get(k) ?? 0}`
		}))
	]);
	const sourceOptions = $derived([
		{ value: 'all', label: 'Every source' },
		...sources.map((s) => ({ value: s, label: s }))
	]);

	async function loadRest(cursor: string | null) {
		try {
			while (cursor) {
				const more = await listWanted({ cursor, limit: 100 });
				const have = new Set(wants.map((w) => w.id));
				wants = [...wants, ...more.items.filter((w) => !have.has(w.id))];
				cursor = more.next_cursor;
			}
		} catch (e) {
			toasts.error("Couldn't load every wanted item", e);
		} finally {
			loading = false;
		}
	}

	async function refreshReview() {
		try {
			review = (await listReview()).items;
		} catch {
			// Review is extra; the list stays usable.
		}
		void counts.refresh();
	}

	async function refreshAll() {
		menuOpen = false;
		loading = true;
		try {
			const first = await listWanted({ limit: 100 });
			wants = first.items;
			void loadRest(first.next_cursor);
		} catch (e) {
			loading = false;
			toasts.error("Couldn't refresh", e);
		}
		void refreshReview();
	}

	onMount(() => {
		void loadRest(data.first.next_cursor);
		const stop = subscribe(WANTED_STREAM, (raw) => {
			const e = raw as WantEvent;
			if (e.type === 'snapshot') {
				const fresh = new Map(e.patterns.map((w) => [w.id, w]));
				wants = wants.map((w) => fresh.get(w.id) ?? w);
			} else wants = applyWantEvent(wants, e);
		});
		const onVisible = () => document.visibilityState === 'visible' && void refreshReview();
		document.addEventListener('visibilitychange', onVisible);
		return () => {
			stop();
			document.removeEventListener('visibilitychange', onVisible);
		};
	});

	function toggle(ids: string[], on: boolean) {
		selected = withEach(selected, ids, on);
		selecting = true;
	}

	function clearSelection() {
		selected = new Set();
		selecting = false;
	}

	async function setEnabled(enabled: boolean) {
		busy = true;
		const ids = [...selected];
		const results = await Promise.allSettled(ids.map((id) => patchWant(id, { enabled })));
		const done = results.flatMap((r) => (r.status === 'fulfilled' ? [r.value] : []));
		wants = wants.map((w) => done.find((d) => d.id === w.id) ?? w);
		const failed = ids.length - done.length;
		if (failed) toasts.show(`${failed} of ${ids.length} couldn't be changed.`, { kind: 'error' });
		else toasts.show(enabled ? `Looking for ${done.length} again.` : `Paused ${done.length}.`);
		busy = false;
		clearSelection();
	}

	async function remove() {
		const ids = [...selected];
		const { deleted } = await deleteWants(ids);
		wants = wants.filter((w) => !selected.has(w.id));
		confirmDelete = false;
		toasts.show(`Deleted ${deleted}.`);
		clearSelection();
	}

	const selectShown = () =>
		toggle(
			shown.map((w) => w.id),
			true
		);
</script>

<svelte:head><title>Wanted · kobload</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Wanted</h1>
			<p class="muted intro">
				What Kobbler has asked kobload to find: {wants.length}{loading ? '+' : ''} titles. Kobbler adds
				and removes these, so you rarely need to.
			</p>
		</div>
		<div class="menu-anchor">
			<button
				class="icon-btn ringed"
				type="button"
				aria-label="More"
				aria-haspopup="menu"
				aria-expanded={menuOpen}
				onclick={() => (menuOpen = !menuOpen)}
			>
				<Ellipsis size={20} />
			</button>
			<Menu open={menuOpen} onClose={() => (menuOpen = false)} label="Wanted actions">
				<button
					role="menuitem"
					type="button"
					onclick={() => {
						menuOpen = false;
						selecting = true;
					}}
				>
					Select
				</button>
				<button role="menuitem" type="button" onclick={refreshAll}>Refresh</button>
				<a role="menuitem" href={link('/troubleshoot/names')}>Remembered names</a>
			</Menu>
		</div>
	</header>

	<ReviewSection
		title="Is this the right one?"
		sub="We grabbed these but weren't sure. Your answer teaches kobload."
		items={review.filter((r) => r.kind === 'doubtful')}
		{focus}
		onchange={refreshReview}
	/>

	{#if wants.length}
		<div class="filters">
			<div class="scroll">
				<Segmented label="State" options={stateOptions} bind:value={stateF} />
			</div>
			<div class="scroll"><Segmented label="Kind" options={kindOptions} bind:value={kindF} /></div>
			{#if advanced.on && sources.length > 1}
				<div class="scroll">
					<Segmented label="Asked by" options={sourceOptions} bind:value={sourceF} />
				</div>
			{/if}
			<div class="list-tools">
				<label class="list-search">
					<Search size={18} aria-hidden="true" />
					<input
						class="input"
						type="search"
						placeholder="Search"
						aria-label="Search wanted"
						bind:value={search}
					/>
				</label>
				{#if selecting}
					<button class="btn btn-ghost btn-sm" type="button" onclick={selectShown}>
						Select all {shown.length}
					</button>
				{/if}
			</div>
		</div>
	{/if}

	{#if shown.length}
		<WantList
			wants={shown}
			{rules}
			{selecting}
			{selected}
			expandAll={!!search.trim()}
			ontoggle={toggle}
			onselect={(id) => toggle([id], true)}
		/>
	{:else if loading}
		<p class="muted empty">Loading…</p>
	{:else if wants.length}
		<EmptyState title="Nothing matches" detail="Try another state, kind or search." />
	{:else}
		<EmptyState
			title="Nothing wanted yet"
			detail="When you ask Kobbler for something it can't find in your library, it shows up here."
		/>
	{/if}

	<ReviewSection
		title="Not found in time"
		sub="Past their date with nothing that matched. We keep looking either way."
		items={review.filter((r) => r.kind !== 'doubtful')}
		{focus}
		folded
		onchange={refreshReview}
	/>

	{#if selecting && selected.size}
		<BulkBar
			label="Selected wanted items"
			count="{selected.size} selected"
			onClear={clearSelection}
		>
			{#snippet actions()}
				<button
					class="btn btn-quiet"
					type="button"
					disabled={busy}
					onclick={() => setEnabled(false)}
				>
					Pause
				</button>
				<button
					class="btn btn-quiet"
					type="button"
					disabled={busy}
					onclick={() => setEnabled(true)}
				>
					Resume
				</button>
			{/snippet}
			{#snippet more()}
				<button role="menuitem" type="button" class="danger" onclick={() => (confirmDelete = true)}>
					Delete
				</button>
			{/snippet}
		</BulkBar>
	{:else if selecting}
		<div class="select-hint">
			<span class="muted">Tick the ones to change.</span>
			<button class="btn btn-ghost btn-sm" type="button" onclick={clearSelection}>Done</button>
		</div>
	{/if}
</div>

{#if confirmDelete}
	<Confirm
		title="Delete {selected.size} wanted {selected.size === 1 ? 'item' : 'items'}?"
		message="kobload stops looking for them. Kobbler may send them again the next time it syncs."
		onConfirm={remove}
		onCancel={() => (confirmDelete = false)}
	/>
{/if}

<style>
	.intro {
		margin-top: 6px;
		max-width: 70ch;
	}
	.menu-anchor {
		position: relative;
	}
	.filters {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: var(--s3);
		margin-bottom: var(--s4);
	}
	.scroll {
		max-width: 100%;
	}
	.filters .list-tools {
		width: 100%;
	}
	.select-hint {
		display: flex;
		align-items: center;
		gap: var(--s3);
		margin-top: var(--s3);
	}
</style>
