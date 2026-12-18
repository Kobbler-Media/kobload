<script lang="ts">
	import { untrack } from 'svelte';
	import { EmptyState, toasts } from '@koblibs/ui';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { listDefinitions, type Definition } from '#lib/api/indexers.js';
	import { updateDefinitions } from '#lib/api/tools.js';
	import { link } from '#lib/shell/link.js';
	import ToolHead from '#lib/troubleshoot/ToolHead.svelte';

	let { data } = $props();

	let defs = $state.raw<Definition[]>(untrack(() => data.definitions));
	let q = $state('');
	let updating = $state(false);

	const shown = $derived(
		q.trim()
			? defs.filter((d) =>
					[d.name, d.description, d.language ?? '', d.site_type ?? '', ...d.links].some((v) =>
						v.toLowerCase().includes(q.trim().toLowerCase())
					)
				)
			: defs
	);

	const host = (url: string) => {
		try {
			return new URL(url).hostname;
		} catch {
			return url;
		}
	};
	const TYPE: Record<string, string> = {
		public: 'Public',
		private: 'Private',
		'semi-private': 'Semi-private'
	};

	async function update() {
		updating = true;
		try {
			const r = await updateDefinitions();
			defs = await listDefinitions();
			toasts.show(`Updated: ${r.downloaded} recipes downloaded, ${r.total} loaded.`);
		} catch (e) {
			toasts.error("Couldn't update the site definitions", e);
		} finally {
			updating = false;
		}
	}
</script>

<div class="page">
	<ToolHead
		back={link('/troubleshoot')}
		title="Site definitions"
		sub="The recipes kobload uses to search torrent sites, from Prowlarr's shared collection. They update weekly on their own."
	>
		{#snippet actions()}
			<button class="btn btn-primary" disabled={updating} onclick={update}>
				{updating ? 'Updating…' : 'Update from GitHub'}
			</button>
		{/snippet}
	</ToolHead>

	<div class="list-tools">
		<label class="list-search">
			<SearchIcon size={18} aria-hidden="true" />
			<span class="sr-only">Filter sites</span>
			<input class="input" type="search" placeholder="Site, language or address" bind:value={q} />
		</label>
		<span class="muted count">{shown.length} of {defs.length}</span>
	</div>

	{#if shown.length}
		<ul class="grid">
			{#each shown as d (d.name)}
				<li>
					<div class="top">
						<strong>{d.name}</strong>
						<span class="tags">
							{#if d.site_type}<span>{TYPE[d.site_type] ?? d.site_type}</span>{/if}
							{#if d.language}<span>{d.language}</span>{/if}
						</span>
					</div>
					{#if d.description}<p>{d.description}</p>{/if}
					<div class="foot">
						{#each d.links.slice(0, 3) as l (l)}<a
								href={l}
								target="_blank"
								rel="external noreferrer noopener"
							>
								{host(l)}
							</a>{/each}
						{#if d.settings.length}<span class="muted">
								asks for {d.settings.length} setting{d.settings.length === 1 ? '' : 's'}
							</span>{/if}
					</div>
				</li>
			{/each}
		</ul>
	{:else}
		<EmptyState
			title={defs.length ? 'No site matches' : 'No definitions loaded'}
			detail={defs.length ? 'Try another name.' : 'Update from GitHub to fetch them.'}
		/>
	{/if}
</div>

<style>
	.list-tools {
		margin-bottom: 20px;
	}
	.count {
		font-size: var(--fs-sm);
	}
	.grid {
		list-style: none;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr));
		gap: 12px;
	}
	li {
		display: grid;
		gap: 8px;
		align-content: start;
		padding: 16px;
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		min-width: 0;
	}
	.top {
		display: flex;
		justify-content: space-between;
		gap: 8px;
		flex-wrap: wrap;
	}
	strong {
		font-weight: 650;
		overflow-wrap: anywhere;
	}
	.tags {
		display: flex;
		gap: 4px;
	}
	.tags span {
		font-size: var(--fs-xs);
		padding: 2px 8px;
		border-radius: var(--pill);
		background: var(--elev3);
		color: var(--text-md);
	}
	p {
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.foot {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		font-size: var(--fs-xs);
	}
	.foot a {
		color: var(--action);
	}
</style>
