<script lang="ts">
	import { onMount } from 'svelte';
	import { SectionCard, toasts } from '@koblibs/ui';
	import {
		bootstrapHashIndex,
		hashIndexStats,
		importHashIndex,
		type HashImportSource,
		type HashIndexStats
	} from '#lib/api/debrid.js';
	import { maybe } from '#lib/api/load.js';

	let stats = $state<HashIndexStats | null>(null);
	let busy = $state<string | null>(null);
	let file = $state<FileList | null>(null);
	let note = $state('');

	const SOURCES: { key: HashImportSource; label: string }[] = [
		{ key: 'rarbg', label: 'RARBG' },
		{ key: 'tpb', label: 'TPB' },
		{ key: 'dmm', label: 'DMM' },
		{ key: 'magnetdb', label: 'MagnetDB' },
		{ key: 'all', label: 'All of them' }
	];

	async function refresh() {
		stats = (await maybe(hashIndexStats()).catch(() => undefined)) ?? null;
	}
	onMount(refresh);

	async function run(key: string, fn: () => Promise<unknown>, done: string) {
		busy = key;
		note = '';
		try {
			await fn();
			note = done;
		} catch (e) {
			toasts.error("That didn't start", e);
		} finally {
			busy = null;
		}
	}

	async function upload() {
		const f = file?.[0];
		if (!f) return;
		busy = 'file';
		note = '';
		try {
			const r = await bootstrapHashIndex(f);
			note = `Loading ${r.file_size_mb} MB in the background.`;
		} catch (e) {
			toasts.error("That didn't start", e);
		} finally {
			busy = null;
		}
	}
</script>

<SectionCard
	id="hash-index"
	title="Streaming hash index"
	help="Torrents kobload can look up instantly for debrid streams."
	advancedOnly
>
	<p class="total">
		{#if stats}
			<b>{stats.total.toLocaleString()}</b> torrents indexed
			{#if Object.keys(stats.by_source).length}
				<span class="by">
					({Object.entries(stats.by_source)
						.map(([k, v]) => `${k} ${v.toLocaleString()}`)
						.join(', ')})
				</span>
			{/if}
		{:else}
			Not loaded yet.
		{/if}
		<button type="button" class="btn btn-quiet btn-sm" onclick={refresh}>Refresh</button>
	</p>

	<div class="row">
		<span class="label">Load from a file</span>
		<span class="help">A .tsv.gz export of hashes and names.</span>
		<div class="ctl">
			<input type="file" accept=".tsv.gz,.gz" bind:files={file} aria-label="Hash index file" />
			<button
				type="button"
				class="btn btn-quiet btn-sm"
				disabled={!file?.length || busy === 'file'}
				onclick={upload}
			>
				{busy === 'file' ? 'Uploading…' : 'Load it'}
			</button>
		</div>
	</div>

	<div class="row">
		<span class="label">Import public dumps</span>
		<span class="help">
			Downloads a public dump and adds its hashes. Each takes a while and runs in the background.
		</span>
		<div class="ctl">
			{#each SOURCES as s (s.key)}
				<button
					type="button"
					class="btn btn-quiet btn-sm"
					disabled={busy !== null}
					onclick={() =>
						run(s.key, () => importHashIndex(s.key), `Importing ${s.label} in the background.`)}
				>
					{busy === s.key ? 'Starting…' : s.label}
				</button>
			{/each}
		</div>
	</div>
	{#if note}<p class="note" role="status">{note}</p>{/if}
</SectionCard>

<style>
	.total {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
		margin: 0 0 8px;
	}
	.by {
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
	.row {
		display: flex;
		flex-direction: column;
		gap: 4px;
		padding: 12px 0;
		border-top: 1px solid var(--line-soft);
	}
	.label {
		font-weight: 600;
	}
	.help {
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
	.ctl {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		align-items: center;
		margin-top: 4px;
	}
	.ctl input[type='file'] {
		max-width: 100%;
		font-size: var(--fs-sm);
	}
	.note {
		margin: 8px 0 0;
		color: var(--text-md);
		font-size: var(--fs-sm);
	}
</style>
