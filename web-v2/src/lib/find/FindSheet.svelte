<script lang="ts">
	import Download from '@lucide/svelte/icons/download';
	import Search from '@lucide/svelte/icons/search';
	import { untrack } from 'svelte';
	import {
		advanced,
		formatAge,
		formatBytes,
		Modal,
		ScoreBar,
		Segmented,
		toasts
	} from '@koblibs/ui';
	import { grab } from '#lib/api/downloads.js';
	import { listMediaTypes } from '#lib/api/media-types.js';
	import { listQualityProfiles } from '#lib/api/quality.js';
	import { searchReleases, type ReleaseResult } from '#lib/api/search.js';
	import { interpret } from '#lib/api/tools.js';
	import { route } from '#lib/shell/link.js';
	import { ui } from '#lib/state/ui.svelte.js';
	import {
		buildWant,
		canGrab,
		FIND_KINDS,
		grabRequest,
		readAs,
		rulesFor,
		rulesKind,
		score100,
		type Rules
	} from './find.js';

	const SHOWN = 10;

	let query = $state('');
	let mediaType = $state('');
	let rulesId = $state('');
	let allRules = $state<Rules[]>([]);
	let mediaTypes = $state<{ key: string; name: string }[]>([]);
	let results = $state<ReleaseResult[] | null>(null);
	let said = $state('');
	let rulesNote = $state('');
	let searching = $state(false);
	let error = $state('');
	let showAll = $state(false);
	let grabbing = $state<string | null>(null);
	let grabbed = $state<Record<string, string>>({});
	let input = $state<HTMLInputElement>();

	const rules = $derived(rulesFor(allRules, mediaType));
	// The everyday kinds; Advanced adds every media type the server knows (v1's full picker).
	const kinds = $derived(
		advanced.on
			? [
					...FIND_KINDS,
					...mediaTypes
						.filter((m) => !FIND_KINDS.some((k) => k.value === m.key))
						.map((m) => ({ value: m.key, label: m.name }))
				]
			: FIND_KINDS
	);
	const sites = $derived(new Set(results?.map((r) => r.indexer)).size);
	const visible = $derived(results ? (showAll ? results : results.slice(0, SHOWN)) : []);

	$effect(() => {
		if (!ui.findOpen) return;
		const q = ui.findQuery;
		untrack(() => {
			query = q;
			results = null;
			error = '';
			grabbed = {};
			listQualityProfiles()
				.then((r) => (allRules = r as Rules[]))
				.catch(() => (allRules = []));
			listMediaTypes()
				.then((m) => (mediaTypes = m as { key: string; name: string }[]))
				.catch(() => (mediaTypes = []));
			queueMicrotask(() => input?.focus());
			if (q.trim()) void run();
		});
	});

	$effect(() => {
		if (rulesId && !rules.some((r) => r.id === rulesId)) rulesId = '';
	});

	async function run(e?: SubmitEvent) {
		e?.preventDefault();
		const q = query.trim();
		if (!q) return;
		searching = true;
		error = '';
		showAll = false;
		try {
			let want: Record<string, unknown> | null = null;
			if (rulesKind(mediaType)) {
				const parsed = await interpret(q, mediaType).catch(() => undefined);
				want = parsed ? buildWant(parsed.parsed.media, rulesId || null) : null;
			}
			const res = await searchReleases({
				patterns: [q],
				media_type: mediaType || undefined,
				media_want: want ?? undefined,
				auto_download: false
			});
			results = res.results;
			said = want ? readAs(want) : '';
			const chosen = rules.find((r) => r.id === rulesId);
			rulesNote = !want
				? chosen
					? `We couldn't tell exactly what this is, so scores ignore your ${chosen.name} rules. Grab still uses them.`
					: ''
				: chosen
					? `Scores use your ${chosen.name} rules.`
					: 'Scores use your default rules for this kind.';
		} catch (err) {
			error = err instanceof Error ? err.message : 'The search failed.';
			results = null;
		} finally {
			searching = false;
		}
	}

	async function take(r: ReleaseResult) {
		grabbing = r.guid;
		try {
			const res = await grab(grabRequest(r, mediaType, rulesId || null));
			grabbed = { ...grabbed, [r.guid]: res.id };
			toasts.show(`Downloading ${r.title}`);
		} catch (err) {
			toasts.error(`Couldn't grab ${r.title}`, err);
		} finally {
			grabbing = null;
		}
	}

	function close() {
		ui.findOpen = false;
	}
</script>

{#if ui.findOpen}
	<Modal title="Find a release" sheet bottomSheet width="860px" onClose={close}>
		<form class="bar" onsubmit={run} role="search">
			<label class="q">
				<Search size={18} aria-hidden="true" />
				<input
					bind:this={input}
					type="search"
					bind:value={query}
					placeholder="A title, an episode like stick s02e09, or a release name"
					aria-label="Find a release"
				/>
			</label>
			<button type="submit" class="btn btn-primary" disabled={searching || !query.trim()}>
				{searching ? 'Searching…' : 'Search'}
			</button>
		</form>
		<div class="filters">
			<Segmented label="Kind" options={kinds} bind:value={mediaType} />
			{#if rules.length}
				<label class="rules">
					<span>Rules</span>
					<select class="select" bind:value={rulesId}>
						<option value="">Default</option>
						{#each rules as r (r.id)}<option value={r.id}>
								{r.name}{r.is_default ? ' (default)' : ''}
							</option>{/each}
					</select>
				</label>
			{/if}
		</div>

		{#if error}
			<p class="err" role="alert">{error}</p>
		{:else if results}
			<p class="summary">
				{#if said}We read this as <b>{said}</b>.{/if}
				{results.length
					? `${results.length} release${results.length === 1 ? '' : 's'} from ${sites} site${sites === 1 ? '' : 's'}, best first.`
					: 'Nothing matched.'}
				{rulesNote}
			</p>
			<ul class="results">
				{#each visible as r (r.guid)}
					{const score = $derived(score100(r))}
					<li>
						<div class="rel">
							<span class="name">{r.title}</span>
							<span class="meta">
								{[
									r.indexer,
									formatBytes(r.size),
									r.publish_date ? formatAge(r.publish_date) : '',
									r.protocol
								]
									.filter(Boolean)
									.join(' · ')}
							</span>
							{#if grabbed[r.guid]}
								<a
									class="ok"
									href={route('/downloads/[id]', { id: grabbed[r.guid] })}
									onclick={close}
								>
									Downloading now. See it
								</a>
							{/if}
						</div>
						<div class="score"><ScoreBar value={score} /><b>{score}</b></div>
						<button
							type="button"
							class="btn btn-quiet btn-sm"
							disabled={!canGrab(r) || grabbing !== null || !!grabbed[r.guid]}
							onclick={() => take(r)}
						>
							<Download size={16} aria-hidden="true" />
							{grabbed[r.guid] ? 'Grabbed' : grabbing === r.guid ? 'Grabbing…' : 'Grab'}
						</button>
					</li>
				{/each}
			</ul>
			{#if results.length > SHOWN && !showAll}
				<button type="button" class="more" onclick={() => (showAll = true)}>
					Show {results.length - SHOWN} more
				</button>
			{/if}
		{:else if !searching}
			<p class="summary">
				Searches every place kobload looks. Pick a kind to use your rules and get scores that know
				what you meant.
			</p>
		{/if}

		{#snippet footer()}
			<span class="foot">Grab starts the download straight away.</span>
			<span class="foot">Ctrl K anywhere</span>
		{/snippet}
	</Modal>
{/if}

<style>
	.bar {
		display: flex;
		gap: 8px;
	}
	.q {
		flex: 1;
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: var(--hit);
		padding: 0 16px;
		border-radius: var(--pill);
		background: var(--elev2);
		border: 1px solid var(--line);
		color: var(--text-lo);
	}
	.q input {
		flex: 1;
		min-width: 0;
		background: none;
		border: 0;
		outline: none;
		color: var(--text-hi);
		font: inherit;
	}
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 12px;
		margin: 14px 0 6px;
	}
	.filters > :global(*) {
		max-width: 100%;
		overflow-x: auto;
	}
	.rules {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.summary {
		margin: 14px 0 6px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.err {
		color: var(--err);
	}
	.results {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.results li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 140px auto;
		align-items: center;
		gap: 16px;
		padding: 12px 0;
		border-top: 1px solid var(--line-soft);
	}
	.rel {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}
	.name {
		font-weight: 600;
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.meta {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.ok {
		font-size: var(--fs-xs);
		color: var(--ok);
	}
	.score {
		display: flex;
		align-items: center;
		gap: 10px;
		font-variant-numeric: tabular-nums;
	}
	.score :global(*:first-child) {
		flex: 1;
	}
	.more {
		min-height: var(--hit);
		color: var(--action);
		font-weight: 600;
	}
	.foot {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.foot + .foot {
		margin-left: auto;
	}
	@media (max-width: 720px) {
		.results li {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.score {
			grid-column: 1;
		}
		.results li button {
			grid-row: 1 / span 2;
			grid-column: 2;
		}
		.foot + .foot {
			display: none;
		}
	}
</style>
