<script lang="ts">
	import { Confirm, StatusPill, toasts } from '@koblibs/ui';
	import { goto } from '$app/navigation';
	import { deleteSession, exportSession } from '#lib/api/logs.js';
	import { link, route } from '#lib/shell/link.js';
	import ComparePanel from '#lib/troubleshoot/ComparePanel.svelte';
	import { saveJson } from '#lib/troubleshoot/download.js';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import Panel from '#lib/troubleshoot/Panel.svelte';
	import ReleaseTable from '#lib/troubleshoot/ReleaseTable.svelte';
	import { ranked, thingOf, verdict } from '#lib/troubleshoot/scoring.js';
	import { formatMs, outcomePill, sessionTitle, triggerLabel } from '#lib/troubleshoot/sessions.js';
	import SitesAsked from '#lib/troubleshoot/SitesAsked.svelte';
	import { when } from '#lib/troubleshoot/time.js';
	import ToolHead from '#lib/troubleshoot/ToolHead.svelte';
	import TryName from '#lib/troubleshoot/TryName.svelte';

	let { data } = $props();

	const s = $derived(data.session);
	const order = $derived(ranked(s.releases));
	const thing = $derived(thingOf(s));
	const learned = $derived(new Set(data.learned));
	const grabbed = $derived(s.outcome === 'downloaded' || s.outcome === 'callback_sent');
	const rankOf = (id: string) => order.findIndex((r) => r.id === id) + 1;

	const back = $derived(
		s.trigger_type === 'feed_sync'
			? { href: link('/troubleshoot/feeds'), label: 'New releases from sites' }
			: s.trigger_type === 'debrid_search'
				? { href: link('/troubleshoot/streaming'), label: 'Streaming log' }
				: { href: link('/troubleshoot/searches'), label: 'Search log' }
	);
	const name = $derived(sessionTitle(s));
	const title = $derived(
		s.trigger_type === 'feed_sync' ? name : s.is_test ? `Test: ${name}` : `Search for ${name}`
	);
	const sub = $derived(
		[
			when(s.started_at),
			`started by ${triggerLabel(s.trigger_type)}`,
			s.provider_calls.length
				? `${s.provider_calls.length} site${s.provider_calls.length === 1 ? '' : 's'}`
				: null,
			`${s.releases_evaluated} release${s.releases_evaluated === 1 ? '' : 's'}`,
			s.duration_ms != null ? `took ${formatMs(s.duration_ms)}` : null
		]
			.filter(Boolean)
			.join(' · ')
	);
	const pill = $derived.by(() => {
		const p = outcomePill(s);
		const best = order.findIndex((r) => r.is_best);
		return grabbed && best >= 0 ? { ...p, label: `${p.label} #${best + 1}` } : p;
	});

	let compare = $state(false);
	let picked = $state<string[]>([]);
	const pair = $derived(
		compare && picked.length === 2
			? picked.map((id) => order.find((r) => r.id === id)).filter((r) => r !== undefined)
			: []
	);

	let deleting = $state(false);

	async function exportJson() {
		try {
			saveJson(await exportSession(s.id), `search-${s.id}.json`);
		} catch (e) {
			toasts.error("Couldn't export it", e);
		}
	}

	async function remove() {
		await deleteSession(s.id);
		toasts.show('Deleted.');
		await goto(back.href);
	}
</script>

<div class="page">
	<ToolHead back={back.href} backLabel={back.label} {title} {sub}>
		{#snippet actions()}
			<StatusPill {...pill} />
			<button class="btn btn-ghost" onclick={exportJson}>Export</button>
			<MoreMenu ringed label="More for this search">
				{#snippet children(close)}
					{#if s.download_id}
						<a
							role="menuitem"
							href={route('/downloads/[id]', { id: s.download_id })}
							onclick={close}
						>
							Open the download
						</a>
					{/if}
					{#if s.watch_pattern_id}
						<a
							role="menuitem"
							href={link('/troubleshoot/searches', { want: s.watch_pattern_id })}
							onclick={close}
						>
							Every search for this want
						</a>
					{/if}
					<hr />
					<button role="menuitem" class="danger" onclick={() => (close(), (deleting = true))}>
						Delete this entry…
					</button>
				{/snippet}
			</MoreMenu>
		{/snippet}
	</ToolHead>

	{#if s.is_test}
		<div class="banner" role="status">
			<span>A test: nothing was downloaded.</span>
			{#if s.watch_pattern_id}<a
					href={link('/troubleshoot/searches', { want: s.watch_pattern_id })}
				>
					See this want's next searches
				</a>{/if}
		</div>
	{/if}
	{#if s.error_message}
		<div class="banner bad" role="alert">{s.error_message}</div>
	{/if}

	<p class="verdict">{verdict(s)}</p>

	<div class="grid">
		<Panel>
			{#if order.length}
				<ReleaseTable releases={order} {thing} {grabbed} {learned} bind:compare bind:picked />
			{:else}
				<p class="muted">No releases were looked at.</p>
			{/if}
		</Panel>
		<div class="side">
			{#if pair.length === 2}
				<ComparePanel
					a={pair[0]}
					b={pair[1]}
					rankA={rankOf(pair[0].id)}
					rankB={rankOf(pair[1].id)}
				/>
			{:else if compare}
				<Panel title="Compare">
					<p class="muted">Tick two releases to see them side by side.</p>
				</Panel>
			{/if}
			<SitesAsked calls={s.provider_calls} queries={s.search_queries ?? []} />
			{#if s.watch_pattern_id}
				<TryName want={s.watch_pattern_id} />
			{/if}
		</div>
	</div>
</div>

{#if deleting}
	<Confirm
		title="Delete this entry?"
		message="It goes from the log for good. The download it led to, if any, stays."
		onConfirm={remove}
		onCancel={() => (deleting = false)}
	/>
{/if}

<style>
	.banner {
		display: flex;
		flex-wrap: wrap;
		gap: 8px 16px;
		align-items: center;
		justify-content: space-between;
		padding: 12px 16px;
		border-radius: var(--r2);
		background: color-mix(in srgb, var(--warn) 12%, transparent);
		margin-bottom: 16px;
	}
	.banner a {
		color: var(--action);
		font-weight: 600;
	}
	.banner.bad {
		background: color-mix(in srgb, var(--err) 12%, transparent);
	}
	.verdict {
		padding: 20px 24px;
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		font-weight: 650;
		font-size: var(--fs-lg);
		margin-bottom: 24px;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 360px);
		gap: 24px;
		align-items: start;
	}
	.side {
		display: grid;
		gap: 16px;
	}
	@media (max-width: 1100px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (max-width: 720px) {
		.verdict {
			padding: 16px;
			font-size: var(--fs-md);
		}
	}
</style>
