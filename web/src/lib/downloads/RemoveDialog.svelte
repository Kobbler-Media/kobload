<script lang="ts">
	import { Modal } from '@koblibs/ui';
	import { clearFinished, removeDownload } from '#lib/api/downloads.js';
	import type { DownloadListItem } from '#lib/api/types.js';
	import { cleanupCounts, protocolName, removeTitle } from './remove.js';

	let {
		items,
		mode,
		cancel = false,
		onDone,
		onClose
	}: {
		/** remove: these downloads. clear: the loaded list; the server clears every finished one. */
		items: DownloadListItem[];
		mode: 'remove' | 'clear';
		/** Tick every "also remove from the download app" box to start with. */
		cancel?: boolean;
		onDone: (removed: number) => void;
		onClose: () => void;
	} = $props();

	const counts = $derived(cleanupCounts(items, mode));
	// Usenet copies are useless once kobload lets go; torrents may still be sharing, so they stay unless asked.
	let flags = $derived<Record<string, boolean>>(
		Object.fromEntries(Object.keys(counts).map((p) => [p, cancel || p === 'usenet']))
	);

	let busy = $state(false);
	let error = $state('');

	async function confirm() {
		busy = true;
		error = '';
		const chosen = Object.keys(flags).filter((p) => flags[p]);
		try {
			if (mode === 'clear') {
				const r = await clearFinished(chosen);
				onDone(r?.deleted ?? 0);
			} else {
				for (const d of items) await removeDownload(d.id, chosen.includes(d.protocol));
				onDone(items.length);
			}
		} catch (e) {
			error = e instanceof Error ? e.message : 'That did not work.';
		} finally {
			busy = false;
		}
	}
</script>

<Modal title={removeTitle(items, mode)} width="460px" {onClose}>
	{#if mode === 'clear'}
		<p class="muted">
			Finished and failed downloads leave this list. Nothing still downloading is touched.
		</p>
	{:else if items.length === 1}
		<p class="name">{items[0].title ?? items[0].name}</p>
	{/if}
	{#if Object.keys(counts).length}
		<fieldset>
			<legend>In the download app</legend>
			{#each Object.entries(counts) as [proto, n] (proto)}
				<label class="check-hit">
					<input
						type="checkbox"
						checked={flags[proto]}
						disabled={busy}
						onchange={(e) => (flags = { ...flags, [proto]: e.currentTarget.checked })}
					/>
					<span>
						{mode === 'remove' && items.length === 1
							? 'Cancel it and remove it from'
							: 'Also remove them from'}
						{protocolName(proto)}
						{#if mode === 'clear' || items.length > 1}<span class="muted">({n})</span>{/if}
					</span>
				</label>
			{/each}
		</fieldset>
	{/if}
	{#if error}<p class="err" role="alert">{error}</p>{/if}
	{#snippet footer()}
		<button type="button" class="btn btn-quiet" disabled={busy} onclick={onClose}>Cancel</button>
		<button type="button" class="btn btn-danger" disabled={busy} onclick={confirm}>
			{busy ? 'Working…' : mode === 'clear' ? 'Clear finished' : 'Remove'}
		</button>
	{/snippet}
</Modal>

<style>
	.name {
		margin: 0 0 8px;
		word-break: break-word;
	}
	fieldset {
		margin: 12px 0 0;
		padding: 0;
		border: 0;
		display: grid;
		gap: 4px;
	}
	legend {
		margin-bottom: 4px;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	.err {
		color: var(--err);
		font-size: var(--fs-sm);
	}
</style>
