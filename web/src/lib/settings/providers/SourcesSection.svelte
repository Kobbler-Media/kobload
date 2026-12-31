<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { page } from '$app/state';
	import { Confirm, EmptyState, SectionCard, toasts, UsageMeter } from '@koblibs/ui';
	import {
		checkIndexer,
		deleteIndexer,
		resetIndexerHealth,
		syncProwlarr,
		updateIndexer,
		type IndexerSource
	} from '#lib/api/indexers.js';
	import { currentPath } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';
	import ItemRow from '../ItemRow.svelte';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import SettingsPage from '../SettingsPage.svelte';
	import {
		authNotice,
		indexerDraft,
		indexerPayload,
		indexerPill,
		indexerSub,
		indexerUsage,
		prowlarrFeeds,
		visibleIndexers
	} from './indexer.js';
	import IndexerSheet from './IndexerSheet.svelte';
	import type { SourcesData } from './load.js';
	import MigrateSheet from './MigrateSheet.svelte';
	import SolverCard from './SolverCard.svelte';
	import StreamSources from './StreamSources.svelte';

	let { data }: { data: SourcesData } = $props();

	let editing = $state<IndexerSource | null | undefined>(undefined);
	let migrating = $state<IndexerSource | null>(null);
	let removing = $state<IndexerSource | null>(null);
	let syncNote = $state('');

	const names = $derived(Object.fromEntries(data.mediaTypes.map((m) => [m.id, m.name])));
	const shown = $derived(visibleIndexers(data.indexers));
	const groups = $derived([
		{
			id: 'usenet',
			title: 'Usenet indexes',
			help: 'Searched for usenet releases.',
			items: shown.filter((x) => x.handler_type === 'newznab')
		},
		{
			id: 'torrent',
			title: 'Torrent sites',
			help: 'Public and private trackers.',
			items: shown.filter(
				(x) =>
					['torznab', 'cardigann', 'mam', 'torrentday'].includes(x.handler_type) &&
					x.debrid_mode !== 'always'
			)
		},
		{
			id: 'streaming',
			title: 'Streaming only',
			help: 'Used to find something to play, and never for downloads.',
			items: shown.filter(
				(x) =>
					x.handler_type !== 'prowlarr' &&
					x.handler_type !== 'newznab' &&
					x.debrid_mode === 'always'
			)
		},
		{
			id: 'prowlarr',
			title: 'Prowlarr',
			help: 'Sites Prowlarr searches for kobload. You can move them over so kobload asks them itself.',
			items: shown.filter((x) => x.handler_type === 'prowlarr')
		},
		{
			id: 'other',
			title: 'Other places',
			help: '',
			items: shown.filter(
				(x) =>
					!['newznab', 'torznab', 'cardigann', 'mam', 'torrentday', 'prowlarr'].includes(
						x.handler_type
					)
			)
		}
	]);

	/* ?id=<id> and ?add=1 come from the hub; only a URL change opens a sheet, not a reload. */
	$effect(() => {
		const q = page.url.searchParams;
		const id = q.get('id');
		const add = q.get('add');
		untrack(() => {
			if (id) editing = data.indexers.find((x) => x.id === id) ?? undefined;
			else if (add) editing = null;
		});
	});

	async function close() {
		editing = undefined;
		if (page.url.search) await goto(currentPath(), { replace: true, reset: false });
	}

	async function saved(created?: IndexerSource) {
		await close();
		await refreshAll();
		if (created?.handler_type === 'prowlarr') migrating = created;
	}

	async function act(label: string, fn: () => Promise<unknown>, done: string) {
		try {
			await fn();
			toasts.show(done);
			await refreshAll();
		} catch (e) {
			toasts.error(`${label} failed`, e);
		}
	}

	const toggle = (x: IndexerSource) =>
		act(
			x.enabled ? 'Turning it off' : 'Turning it on',
			() =>
				updateIndexer(x.id, {
					...indexerPayload(indexerDraft(x), data.handlers),
					enabled: !x.enabled
				}),
			x.enabled ? `${x.name} is off` : `${x.name} is on`
		);

	async function sync() {
		try {
			const r = await syncProwlarr();
			syncNote = `Prowlarr sync: ${r.created} added, ${r.updated} updated, ${r.disabled} turned off.`;
			await refreshAll();
		} catch (e) {
			toasts.error('Sync failed', e);
		}
	}
</script>

<SettingsPage title="Where we look" help="Sites kobload searches for releases.">
	<div class="tools">
		<button type="button" class="btn btn-primary" onclick={() => (editing = null)}>
			Add a place to search
		</button>
	</div>

	{#if syncNote}<p class="note" role="status">{syncNote}</p>{/if}

	{#if !shown.length}
		<EmptyState
			title="Nowhere to search yet"
			detail="Add a usenet index or a torrent site, and kobload starts looking straight away."
		/>
	{/if}

	<div class="cards">
		{#each groups.filter((g) => g.items.length) as g (g.id)}
			<SectionCard id={g.id} title={g.title} help={g.help}>
				{#each g.items as x (x.id)}
					{const notice = $derived(authNotice(x))}
					{const usage = $derived(indexerUsage(x))}
					<ItemRow
						title={x.name}
						sub={indexerSub(x, names)}
						pill={pill(indexerPill(x))}
						dim={!x.enabled}
						onopen={() => (editing = x)}
					>
						{#if usage}<span class="usage">
								<UsageMeter used={usage.used} max={usage.max} label="Searches today" unit="today" />
							</span>{/if}
						{#if x.handler_type === 'prowlarr'}<span class="feeds">
								{prowlarrFeeds(x, data.indexers)} feeds
							</span>{/if}
						<MoreMenu label="More for {x.name}">
							<button type="button" role="menuitem" onclick={() => (editing = x)}>Edit</button>
							<button
								type="button"
								role="menuitem"
								onclick={() => act('Check', () => checkIndexer(x.id), `Checking ${x.name}`)}
							>
								Check it now
							</button>
							{#if x.consecutive_failures > 0 || x.auth_failed_at}
								<button
									type="button"
									role="menuitem"
									onclick={() =>
										act('Reset', () => resetIndexerHealth(x.id), `${x.name}: trying again`)}
								>
									Reset health and retry
								</button>
							{/if}
							{#if x.handler_type === 'prowlarr'}
								<button type="button" role="menuitem" onclick={sync}>Sync with Prowlarr</button>
								<button type="button" role="menuitem" onclick={() => (migrating = x)}>
									Move its sites to kobload
								</button>
							{/if}
							<button type="button" role="menuitem" onclick={() => toggle(x)}>
								{x.enabled ? 'Turn off' : 'Turn on'}
							</button>
							<hr />
							<button type="button" role="menuitem" class="danger" onclick={() => (removing = x)}>
								Remove…
							</button>
						</MoreMenu>
					</ItemRow>
					{#if notice}<p class="auth" role="alert">{notice}</p>{/if}
				{/each}
			</SectionCard>
		{/each}
		{#if data.streams}<StreamSources
				sources={data.streams}
				onEdit={(id) => (editing = data.indexers.find((x) => x.id === id))}
			/>{/if}
		{#if data.solver}<SolverCard solver={data.solver} />{/if}
	</div>
</SettingsPage>

{#if editing !== undefined}
	<IndexerSheet source={editing} onClose={close} onSaved={saved} />
{/if}

{#if migrating}
	<MigrateSheet
		prowlarr={migrating}
		onClose={() => (migrating = null)}
		onDone={() => void refreshAll()}
	/>
{/if}

{#if removing}
	{const x = $derived(removing)}
	<Confirm
		title="Remove {x.name}?"
		message="kobload stops searching it. Downloads it found stay where they are."
		confirmLabel="Remove"
		onConfirm={async () => {
			await deleteIndexer(x.id);
			removing = null;
			toasts.show(`Removed ${x.name}`);
			await refreshAll();
		}}
		onCancel={() => (removing = null)}
	/>
{/if}

<style>
	.tools {
		display: flex;
		justify-content: flex-end;
		margin-bottom: 16px;
	}
	.cards {
		display: flex;
		flex-direction: column;
		gap: 16px;
	}
	.note {
		margin: 0 0 16px;
		color: var(--text-md);
	}
	.auth {
		margin: 0 0 12px;
		padding: 10px 14px;
		border-radius: var(--r2);
		background: color-mix(in srgb, var(--err) 12%, transparent);
		color: var(--text-hi);
		font-size: var(--fs-sm);
	}
	.feeds {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	@media (max-width: 720px) {
		.usage,
		.feeds {
			display: none;
		}
	}
</style>
