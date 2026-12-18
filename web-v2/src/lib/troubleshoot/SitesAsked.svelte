<script lang="ts">
	import { AdvancedBlock } from '@koblibs/ui';
	import type { ProviderCall } from '#lib/api/logs.js';
	import Panel from './Panel.svelte';
	import { searchedBy } from './scoring.js';
	import { formatMs } from './sessions.js';

	let { calls, queries }: { calls: ProviderCall[]; queries: string[] } = $props();
	let exact = $state(false);

	const results = (c: ProviderCall) => {
		const n = c.results_count;
		const kept = c.results_after_dedup !== n ? `, ${c.results_after_dedup} after duplicates` : '';
		return `${n} result${n === 1 ? '' : 's'}${kept}`;
	};
	const json = (v: unknown) => (v == null ? 'none' : JSON.stringify(v, null, 2));
</script>

<Panel title="Sites we asked" id="sites-title">
	{#if calls.length}
		<ul>
			{#each calls as c (c.id)}
				<li>
					<div>
						<strong>{c.source_name}</strong>
						<span>{searchedBy(c)}</span>
						{#if c.error_message}<span class="bad">{c.error_message}</span>{/if}
					</div>
					<span class="nums">
						{c.status === 'error' || c.status === 'failed' ? 'Failed' : results(c)}{c.duration_ms !=
						null
							? ` · ${formatMs(c.duration_ms)}`
							: ''}
					</span>
					{#if exact}
						<div class="exact">
							<span>
								Query: {c.query ?? 'none'}{c.search_type ? ` (${c.search_type})` : ''} · {c.handler_type}
							</span>
							<AdvancedBlock title="Categories and ids sent">
								<pre>Categories: {json(c.categories)}</pre>
								<pre>External ids: {json(c.external_ids)}</pre>
							</AdvancedBlock>
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{:else}
		<p class="muted">No sites were asked: this came from a feed or a pasted name.</p>
	{/if}
	{#if exact && queries.length}
		<p class="queries">Searched for: {queries.map((q) => `"${q}"`).join(', ')}</p>
	{/if}
	<button class="btn btn-quiet btn-sm link" aria-expanded={exact} onclick={() => (exact = !exact)}>
		{exact ? 'Hide the exact queries' : 'Exact queries sent'}
	</button>
</Panel>

<style>
	ul {
		list-style: none;
		padding: 0;
	}
	li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 4px 12px;
		padding: 10px 0;
		border-bottom: 1px solid var(--line-soft);
	}
	li > div {
		display: grid;
		min-width: 0;
	}
	strong {
		font-weight: 650;
	}
	span {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.nums {
		text-align: right;
		align-self: center;
	}
	.bad {
		color: var(--err);
	}
	.exact {
		grid-column: 1 / -1;
		display: grid;
		gap: 6px;
	}
	pre {
		font-size: var(--fs-xs);
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		color: var(--text-md);
	}
	.queries {
		margin-top: 10px;
		font-size: var(--fs-sm);
		color: var(--text-md);
		overflow-wrap: anywhere;
	}
	.link {
		margin-top: 8px;
		padding-left: 0;
		color: var(--action);
	}
</style>
