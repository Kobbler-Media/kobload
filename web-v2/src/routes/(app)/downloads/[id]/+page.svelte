<script lang="ts">
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import Ellipsis from '@lucide/svelte/icons/ellipsis';
	import File from '@lucide/svelte/icons/file';
	import { onMount } from 'svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { formatBytes, Menu, StatTile, StatusPill, toasts } from '@koblibs/ui';
	import { DOWNLOADS_STREAM, pauseOne, rescan, resumeOne } from '#lib/api/downloads.js';
	import type { DownloadListItem } from '#lib/api/types.js';
	import { eventSteps, headerLine, stats } from '#lib/downloads/detail.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import ProblemCard from '#lib/downloads/ProblemCard.svelte';
	import ReingestDialog from '#lib/downloads/ReingestDialog.svelte';
	import RemoveDialog from '#lib/downloads/RemoveDialog.svelte';
	import { inClient, isActive, isStreamEvent, rowPill, rowTitle } from '#lib/downloads/rows.js';
	import Story from '#lib/downloads/Story.svelte';
	import Troubleshooting from '#lib/downloads/Troubleshooting.svelte';
	import { link, route } from '#lib/shell/link.js';
	import { subscribe } from '#lib/state/events.svelte.js';
	import { ui } from '#lib/state/ui.svelte.js';
	import { pill } from '#lib/ui/tone.js';
	import { wantTitle } from '#lib/wanted/want.js';

	let { data } = $props();

	// The list row's speed has no samples; the chart keeps the detail's.
	let live = $state<Partial<Omit<DownloadListItem, 'speed'>>>({});
	$effect.pre(() => {
		void data.download.id;
		live = {};
	});
	const d = $derived({ ...data.download, ...live });
	const story = $derived(data.story);
	const steps = $derived(story?.steps.length ? story.steps : eventSteps(data.events));
	const numbers = $derived(stats(d, story));
	const files = $derived(
		story?.files ??
			(d.files_json ?? []).map((f) => ({
				name: f.relative_path ?? f.name ?? f.path ?? '',
				size: f.size,
				kind: ''
			}))
	);
	const paused = $derived(d.status === 'paused' || d.pill?.label === 'Paused');

	onMount(() =>
		subscribe(DOWNLOADS_STREAM, (ev) => {
			if (!isStreamEvent(ev) || ev.type === 'snapshot' || ev.download.id !== data.download.id)
				return;
			const statusChanged = ev.download.status !== d.status;
			const { speed: _speed, ...row } = ev.download;
			live = row;
			if (statusChanged) void invalidateAll();
		})
	);

	let menuOpen = $state(false);
	let reingesting = $state(false);
	let removing = $state<{ cancel: boolean } | null>(null);
	let busy = $state(false);

	async function act(fn: () => Promise<unknown>, done: string, fail: string) {
		menuOpen = false;
		busy = true;
		try {
			await fn();
			toasts.show(done);
			await invalidateAll();
		} catch (e) {
			toasts.error(fail, e);
		} finally {
			busy = false;
		}
	}

	const doRescan = () =>
		act(
			async () => {
				const r = await rescan(d.id);
				if (!r.success) throw new Error(r.message);
			},
			'Looked at the files again',
			"Couldn't look at the files again"
		);

	function findAnother() {
		menuOpen = false;
		ui.openFind(d.title ?? d.name, data.want ?? null);
	}

	function onaction(action: string) {
		if (action === 'reingest') reingesting = true;
		else if (action === 'pick_another') findAnother();
		// No endpoint does this yet; the ruled-out words live with the rules.
		else if (action === 'skip_soundtracks') void goto(link('/settings/rules'));
	}
</script>

<svelte:head><title>{rowTitle(d)} · kobload</title></svelte:head>

<div class="page">
	<a class="back" href={link('/downloads')}>
		<ChevronLeft size={16} aria-hidden="true" /> Downloads
	</a>

	<header class="head">
		<KindTile kind={d.kind} size="lg" />
		<div class="what">
			<h1>{rowTitle(d)}</h1>
			<p class="muted">{headerLine(d)}</p>
			{#if data.want}
				<a class="want" href={route('/wanted/[id]', { id: data.want.id })}>
					For {wantTitle(data.want)} in Wanted
				</a>
			{/if}
		</div>
		<div class="actions">
			<StatusPill {...pill(rowPill(d))} />
			<span class="anchor">
				<button
					type="button"
					class="icon-btn ringed"
					aria-label="More for this download"
					aria-haspopup="menu"
					aria-expanded={menuOpen}
					disabled={busy}
					onclick={() => (menuOpen = !menuOpen)}
				>
					<Ellipsis size={20} />
				</button>
				<Menu
					open={menuOpen}
					onClose={() => (menuOpen = false)}
					label="Download actions"
					width="280px"
				>
					{#if paused}
						<button
							type="button"
							role="menuitem"
							onclick={() => act(() => resumeOne(d.id), 'Resumed', "Couldn't resume it")}
						>
							Resume
						</button>
					{:else if isActive(d)}
						<button
							type="button"
							role="menuitem"
							onclick={() =>
								act(() => pauseOne(d.id), 'Paused. It keeps its place.', "Couldn't pause it")}
						>
							Pause
						</button>
					{/if}
					<button
						type="button"
						role="menuitem"
						disabled={isActive(d)}
						onclick={() => ((menuOpen = false), (reingesting = true))}
					>
						Send to Kobbler again
					</button>
					<button type="button" role="menuitem" disabled={isActive(d)} onclick={doRescan}>
						Rescan files
					</button>
					<button type="button" role="menuitem" onclick={findAnother}>
						Find another release
					</button>
					<hr />
					<button
						type="button"
						role="menuitem"
						class="danger"
						onclick={() => ((menuOpen = false), (removing = { cancel: false }))}
					>
						Remove
					</button>
					<button
						type="button"
						role="menuitem"
						class="danger"
						onclick={() => ((menuOpen = false), (removing = { cancel: true }))}
					>
						{inClient(d)
							? 'Remove and cancel in the download app'
							: 'Remove, also from the download app'}
					</button>
				</Menu>
			</span>
		</div>
	</header>

	{#if numbers.length}
		<div class="numbers">
			{#each numbers as n (n.label)}<StatTile
					value={n.value}
					unit={n.unit}
					label={n.label}
				/>{/each}
		</div>
	{/if}

	{#if story?.problem}
		<ProblemCard problem={story.problem} {onaction} />
	{:else if d.status === 'failed' && d.error}
		<section class="failed" aria-label="What went wrong">
			<strong>It failed.</strong>
			{d.error}
		</section>
	{/if}

	<div class="cols">
		<section class="card story" aria-labelledby="story-h">
			<h2 id="story-h">What happened</h2>
			{#if steps.length}
				<Story {steps} speed={d.speed} />
			{:else}
				<p class="muted">Nothing has happened yet.</p>
			{/if}
		</section>

		<aside class="side">
			{#if story?.release}
				<section class="card" aria-labelledby="rel-h">
					<h2 id="rel-h">The release</h2>
					<p class="raw">{story.release.name}</p>
					<dl>
						{#each story.release.fields as [k, v] (k)}<dt>{k}</dt>
							<dd>{v}</dd>{/each}
					</dl>
				</section>
			{:else}
				<section class="card" aria-labelledby="rel-h">
					<h2 id="rel-h">The release</h2>
					<p class="raw">{d.name}</p>
				</section>
			{/if}

			{#if files.length}
				<section class="card" aria-labelledby="files-h">
					<h2 id="files-h">Files <span class="count">{files.length}</span></h2>
					<ul class="files">
						{#each files as f, i (f.name + i)}
							<li>
								<File size={16} aria-hidden="true" /><span class="fname">{f.name}</span><span
									class="size"
								>
									{formatBytes(f.size)}
								</span>
							</li>
						{/each}
					</ul>
				</section>
			{/if}

			{#if story?.same_title.length}
				<section class="card" aria-labelledby="same-h">
					<h2 id="same-h">Same title, other downloads</h2>
					{#each story.same_title as s (s.id)}
						<a class="same" href={route('/downloads/[id]', { id: s.id })}>
							<span class="same-t">
								{s.title}<small>
									{new Date(s.at).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' })}
								</small>
							</span>
							<StatusPill {...pill(s.pill)} />
							<ChevronRight size={16} aria-hidden="true" />
						</a>
					{/each}
				</section>
			{/if}

			<Troubleshooting download={d} events={data.events} />
		</aside>
	</div>
</div>

{#if reingesting}
	<ReingestDialog id={d.id} onDone={() => invalidateAll()} onClose={() => (reingesting = false)} />
{/if}
{#if removing}
	<RemoveDialog
		items={[d]}
		mode="remove"
		cancel={removing.cancel}
		onDone={() => {
			removing = null;
			toasts.show('Removed');
			void goto(link('/downloads'));
		}}
		onClose={() => (removing = null)}
	/>
{/if}

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		min-height: var(--hit);
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.head {
		display: flex;
		align-items: flex-start;
		gap: 20px;
		margin: 4px 0 24px;
	}
	.what {
		flex: 1;
		min-width: 0;
	}
	h1 {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.what p {
		margin: 6px 0 0;
	}
	.want {
		display: inline-flex;
		align-items: center;
		min-height: 32px;
		color: var(--action);
		font-size: var(--fs-sm);
		font-weight: 600;
	}
	.actions {
		display: flex;
		align-items: center;
		gap: 12px;
	}
	.anchor {
		position: relative;
	}
	.numbers {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
		gap: 16px;
		margin-bottom: 24px;
	}
	.failed {
		padding: 16px 20px;
		border-radius: var(--r4);
		border: 1px solid color-mix(in srgb, var(--err) 55%, var(--line));
		background: color-mix(in srgb, var(--err) 8%, var(--elev1));
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(300px, 360px);
		gap: 24px;
		margin-top: 24px;
		align-items: start;
	}
	.side {
		display: grid;
		gap: 16px;
		min-width: 0;
	}
	.card {
		padding: 20px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		min-width: 0;
	}
	.story {
		padding: 24px;
	}
	h2 {
		margin: 0 0 12px;
		font-size: var(--fs-md, 1rem);
	}
	.count {
		float: right;
		font-weight: 400;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.raw {
		margin: 0 0 12px;
		font-size: var(--fs-xs);
		color: var(--text-lo);
		overflow-wrap: anywhere;
	}
	dl {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 8px 12px;
		margin: 0;
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		margin: 0;
		text-align: right;
	}
	.files {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 8px;
	}
	.files li {
		display: flex;
		align-items: center;
		gap: 10px;
		font-size: var(--fs-sm);
	}
	.fname {
		flex: 1;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.size {
		color: var(--text-lo);
		white-space: nowrap;
	}
	.same {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: var(--hit);
		color: inherit;
	}
	.same-t {
		flex: 1;
		display: flex;
		flex-direction: column;
		font-weight: 600;
		font-size: var(--fs-sm);
	}
	.same-t small {
		font-weight: 400;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	@media (max-width: 1100px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (max-width: 720px) {
		.head {
			flex-wrap: wrap;
			gap: 12px;
		}
		.what {
			flex-basis: calc(100% - 80px);
		}
		.actions {
			width: 100%;
			justify-content: space-between;
		}
		.numbers {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 10px;
		}
		.story {
			padding: 18px 14px;
		}
	}
</style>
