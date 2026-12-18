<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { advanced, Confirm, Menu, StatusPill, Switch, toasts } from '@koblibs/ui';
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import Ellipsis from '@lucide/svelte/icons/ellipsis';
	import SearchIcon from '@lucide/svelte/icons/search';
	import {
		deleteMatches,
		deleteWants,
		grabHeld,
		listMatches,
		MATCHES_STREAM,
		patchWant,
		rejectMatch,
		rejectMatches,
		searchNow,
		WANTED_STREAM,
		type MatchEvent,
		type Want,
		type WantEvent,
		type WatchMatch
	} from '#lib/api/wanted.js';
	import { link } from '#lib/shell/link.js';
	import { subscribe } from '#lib/state/events.svelte.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import { pill } from '#lib/ui/tone.js';
	import FoundList from '#lib/wanted/FoundList.svelte';
	import { shortDate } from '#lib/wanted/format.js';
	import { searchLogHref } from '#lib/wanted/links.js';
	import { MATCH_FILTERS, wantDownloads, type MatchFilter } from '#lib/wanted/match.js';
	import WantAdvanced from '#lib/wanted/WantAdvanced.svelte';
	import WantDownloads from '#lib/wanted/WantDownloads.svelte';
	import WantStatus from '#lib/wanted/WantStatus.svelte';
	import { KIND_LABEL } from '#lib/ui/kind.js';
	import { hasRules, lookSentence, wantKind, wantPill, wantTitle } from '#lib/wanted/want.js';

	let { data } = $props();

	// svelte-ignore state_referenced_locally
	let want = $state<Want>(data.want);
	// svelte-ignore state_referenced_locally
	let matches = $state<WatchMatch[]>(data.matches);
	// svelte-ignore state_referenced_locally
	let next = $state<string | null>(data.next);
	let busy = $state(false);
	let menuOpen = $state(false);
	let confirmDelete = $state(false);
	let filter = $state<MatchFilter>('all');
	const filterQuery = (f: MatchFilter) => MATCH_FILTERS.find((x) => x.value === f)?.query ?? {};

	const kind = $derived(wantKind(want));
	const title = $derived(wantTitle(want));
	const profileId = $derived(
		hasRules(want.media_want) ? want.media_want?.quality_profile_id : undefined
	);
	const rules = $derived(
		profileId ? data.profiles.find((p) => p.id === profileId)?.name : undefined
	);
	const sub = $derived(
		[
			KIND_LABEL[kind],
			`Kobbler asked on ${shortDate(want.created_at)}`,
			rules ? `using your ${rules} rules` : ''
		]
			.filter(Boolean)
			.join(' · ')
	);
	const downloads = $derived(wantDownloads(matches, new Map(data.downloads.map((d) => [d.id, d]))));
	const gotAt = $derived(
		matches
			.filter((m) => m.import_confirmed_at && !m.rejected)
			.map((m) => m.import_confirmed_at!)
			.sort()[0]
	);

	onMount(() => {
		const stops = [
			subscribe(WANTED_STREAM, (raw) => {
				const e = raw as WantEvent;
				if (e.type === 'updated' && e.watch_pattern.id === want.id)
					want = { ...want, ...e.watch_pattern };
				if (e.type === 'deleted' && e.id === want.id) {
					toasts.show('Kobbler no longer wants this.');
					void goto(link('/wanted'));
				}
			}),
			subscribe(MATCHES_STREAM, (raw) => {
				const e = raw as MatchEvent;
				if (e.type !== 'created' || e.watch_match.watch_pattern_id !== want.id || filter !== 'all')
					return;
				if (!matches.some((m) => m.id === e.watch_match.id)) matches = [e.watch_match, ...matches];
			})
		];
		return () => stops.forEach((s) => s());
	});

	async function act(fn: () => Promise<void>, fail: string) {
		busy = true;
		menuOpen = false;
		try {
			await fn();
		} catch (e) {
			toasts.error(fail, e);
		} finally {
			busy = false;
		}
	}

	const search = () =>
		act(async () => {
			const r = await searchNow(want);
			toasts.show(
				r?.found === false
					? 'Searched. Nothing new yet.'
					: 'Searching now. Anything we find shows up below.'
			);
		}, "Couldn't start a search");

	const grab = () =>
		act(async () => {
			await grabHeld(want);
			toasts.show('Grabbed the release we were holding. It shows up in Downloads.');
		}, "Couldn't grab it");

	const setEnabled = (enabled: boolean) =>
		act(async () => {
			want = await patchWant(want.id, { enabled });
			toasts.show(enabled ? 'Looking for it again.' : "Paused. We won't look until you resume.");
		}, "Couldn't change that");

	const reject = (m: WatchMatch) =>
		act(async () => {
			await rejectMatch(m.id);
			matches = matches.map((x) =>
				x.id === m.id ? { ...x, rejected: true, rejected_at: new Date().toISOString() } : x
			);
			toasts.show("Blocked. We won't grab that one for this.");
		}, "Couldn't turn it down");

	const more = () =>
		act(async () => {
			if (!next) return;
			const page = await listMatches({
				watch_pattern_id: want.id,
				cursor: next,
				limit: 50,
				...filterQuery(filter)
			});
			const have = new Set(matches.map((m) => m.id));
			matches = [...matches, ...page.items.filter((m) => !have.has(m.id))];
			next = page.next_cursor;
		}, "Couldn't load more");

	const setFilter = (f: MatchFilter) =>
		act(async () => {
			const page = await listMatches({ watch_pattern_id: want.id, limit: 50, ...filterQuery(f) });
			filter = f;
			matches = page.items;
			next = page.next_cursor;
		}, "Couldn't load those");

	async function bulk(what: 'reject' | 'delete', ids: string[]) {
		busy = true;
		try {
			if (what === 'reject') {
				const { rejected } = await rejectMatches(ids);
				const set = new Set(ids);
				matches = matches.map((m) => (set.has(m.id) ? { ...m, rejected: true } : m));
				toasts.show(`Blocked ${rejected}.`);
			} else {
				const { deleted } = await deleteMatches(ids);
				matches = matches.filter((m) => !ids.includes(m.id));
				toasts.show(`Deleted ${deleted} from history.`);
			}
		} catch (e) {
			toasts.error(what === 'reject' ? "Couldn't turn them down" : "Couldn't delete them", e);
		} finally {
			busy = false;
		}
	}

	async function remove() {
		await deleteWants([want.id]);
		toasts.show(`Deleted ${title}.`);
		await goto(link('/wanted'));
	}
</script>

<svelte:head><title>{title} · kobload</title></svelte:head>

<div class="page">
	<a class="back muted" href={link('/wanted')}>
		<ChevronLeft size={16} aria-hidden="true" />Wanted
	</a>

	<header class="head">
		<KindTile {kind} size="lg" />
		<div class="what">
			<h1>{title}</h1>
			<p class="muted">{sub}</p>
		</div>
		<div class="acts">
			<StatusPill {...pill(wantPill(want))} />
			{#if want.status === 'held'}
				<button class="btn btn-quiet" type="button" disabled={busy} onclick={grab}>
					Grab held
				</button>
			{/if}
			<button
				class="btn btn-primary"
				type="button"
				disabled={busy || !want.enabled}
				onclick={search}
			>
				<SearchIcon size={18} aria-hidden="true" />Search now
			</button>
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
				<Menu open={menuOpen} onClose={() => (menuOpen = false)} label="Wanted item actions">
					{#if want.enabled}
						<button role="menuitem" type="button" onclick={() => setEnabled(false)}>
							Pause looking
						</button>
					{:else}
						<button role="menuitem" type="button" onclick={() => setEnabled(true)}>
							Resume looking
						</button>
					{/if}
					<a role="menuitem" href={searchLogHref(want.id)}>Search log for this</a>
					<hr />
					<button
						role="menuitem"
						type="button"
						class="danger"
						onclick={() => {
							menuOpen = false;
							confirmDelete = true;
						}}
					>
						Delete
					</button>
				</Menu>
			</div>
		</div>
	</header>

	<WantStatus {want} {gotAt} />

	<div class="cols">
		<div class="main">
			<FoundList
				wantId={want.id}
				{matches}
				more={!!next}
				{busy}
				{filter}
				onfilter={setFilter}
				onmore={more}
				onreject={reject}
				onbulk={bulk}
			/>
			<WantDownloads {downloads} />
		</div>
		<section class="look">
			<header class="look-h">
				<h2>How we look for it</h2>
				<label class="adv">
					<span>Advanced</span>
					<Switch checked={advanced.on} label="Advanced" onchange={(v) => advanced.set(v)} />
				</label>
			</header>
			<p class="body">{lookSentence(want, rules)}</p>
			<WantAdvanced
				{want}
				profiles={data.profiles}
				{matches}
				onsaved={(w) => (want = { ...want, ...w })}
			/>
		</section>
	</div>
</div>

{#if confirmDelete}
	<Confirm
		title="Delete {title}?"
		message="kobload stops looking for it. Kobbler may send it again the next time it syncs, so to stop for good remove it in Kobbler."
		onConfirm={remove}
		onCancel={() => (confirmDelete = false)}
	/>
{/if}

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		min-height: var(--hit);
		font-size: var(--fs-sm);
	}
	.head {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--s4);
		margin: var(--s3) 0 var(--s5);
	}
	.what {
		flex: 1 1 320px;
		min-width: 0;
	}
	h1 {
		font-size: var(--fs-2xl);
		overflow-wrap: anywhere;
	}
	.acts {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--s3);
	}
	.menu-anchor {
		position: relative;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.35fr) minmax(0, 1fr);
		gap: var(--s4);
		margin-top: var(--s4);
		align-items: start;
	}
	.main {
		display: grid;
		gap: var(--s4);
		min-width: 0;
	}
	.look {
		display: flex;
		flex-direction: column;
		gap: var(--s3);
		min-width: 0;
		padding: var(--s4);
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
	}
	.look-h {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s3);
	}
	.look-h h2 {
		font-size: var(--fs-md);
	}
	.adv {
		display: flex;
		align-items: center;
		gap: var(--s2);
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.body {
		color: var(--text-md);
		line-height: 1.5;
	}
	@media (max-width: 1100px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
