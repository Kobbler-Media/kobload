<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { CheckList, Modal, toasts } from '@koblibs/ui';
	import {
		confirmMigration,
		previewMigration,
		type IndexerSource,
		type MigrationPreview
	} from '#lib/api/indexers.js';
	import { toggled } from '#lib/ui/sets.js';
	import { indexerKind, migrationLabel } from './indexer.js';

	let {
		prowlarr,
		onClose,
		onDone
	}: { prowlarr: IndexerSource; onClose: () => void; onDone: () => void } = $props();

	const source = untrack(() => prowlarr);
	let preview = $state<MigrationPreview | null>(null);
	let error = $state('');
	let selected = $state<Set<number>>(new Set());
	let busy = $state(false);
	let result = $state<{ created: number; errors: string[] } | null>(null);

	onMount(async () => {
		try {
			preview = await previewMigration(source.id);
			selected = new Set(
				preview.indexers.filter((i) => i.status.type === 'will_create').map((i) => i.prowlarr_id)
			);
		} catch (e) {
			error = e instanceof Error ? e.message : "Couldn't ask Prowlarr.";
		}
	});

	const creatable = $derived(
		preview?.indexers.filter((i) => i.status.type === 'will_create') ?? []
	);
	const chosen = $derived(creatable.filter((i) => selected.has(i.prowlarr_id)));
	const allOn = $derived(creatable.length > 0 && chosen.length === creatable.length);
	const counts = $derived({
		new: creatable.length,
		here: preview?.indexers.filter((i) => i.status.type === 'already_exists').length ?? 0,
		skip:
			preview?.indexers.filter(
				(i) => i.status.type === 'unsupported' || i.status.type === 'missing_fields'
			).length ?? 0
	});
	const matched = $derived(
		preview?.download_clients.filter((c) => c.match_status === 'matched').length ?? 0
	);

	function flip(idNum: number) {
		selected = toggled(selected, idNum);
	}

	function flipAll() {
		selected = allOn ? new Set() : new Set(creatable.map((i) => i.prowlarr_id));
	}

	async function go() {
		busy = true;
		error = '';
		try {
			result = await confirmMigration(
				source.id,
				chosen.map((i) => ({
					prowlarr_id: i.prowlarr_id,
					name: i.name,
					handler_type: i.handler_type,
					handler_config: i.handler_config ?? {},
					category_ids: i.category_ids
				}))
			);
			toasts.show(`Moved ${result.created} sites from Prowlarr`);
			onDone();
		} catch (e) {
			error = e instanceof Error ? e.message : "That didn't work.";
		} finally {
			busy = false;
		}
	}
</script>

<Modal
	title="Move sites from Prowlarr"
	subtitle="kobload searches them itself afterwards, without Prowlarr in between."
	sheet
	bottomSheet
	{onClose}
>
	{#if error}<p class="error" role="alert">{error}</p>{/if}
	{#if result}
		<CheckList
			items={[
				{ state: 'ok', title: `Moved ${result.created} sites` },
				...result.errors.map((e) => ({ state: 'err' as const, title: e }))
			]}
			label="What happened"
		/>
	{:else if !preview && !error}
		<p class="muted">Asking Prowlarr…</p>
	{:else if preview}
		<p class="sum">{counts.new} new · {counts.here} already here · {counts.skip} can't move</p>
		<div class="scroll">
			<table>
				<thead>
					<tr>
						<th>
							<input
								type="checkbox"
								class="check-hit"
								checked={allOn}
								onchange={flipAll}
								aria-label="Pick every new site"
								disabled={!creatable.length}
							/>
						</th>
						<th>Site</th>
						<th>Kind</th>
						<th>What happens</th>
					</tr>
				</thead>
				<tbody>
					{#each preview.indexers as item (item.prowlarr_id)}
						{const can = $derived(item.status.type === 'will_create')}
						<tr class={{ dim: !can }}>
							<td>
								<input
									type="checkbox"
									class="check-hit"
									checked={selected.has(item.prowlarr_id)}
									disabled={!can}
									onchange={() => flip(item.prowlarr_id)}
									aria-label="Move {item.name}"
								/>
							</td>
							<td>{item.name}</td>
							<td>{indexerKind(item.handler_type)} · {item.protocol}</td>
							<td>{migrationLabel(item)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
		{#if preview.download_clients.length}
			<details>
				<summary>Download apps ({matched} of {preview.download_clients.length} matched)</summary>
				<ul>
					{#each preview.download_clients as c (c.prowlarr_name)}
						<li>
							{c.prowlarr_name} ({c.prowlarr_implementation}): {c.kobload_client_name
								? `uses ${c.kobload_client_name}`
								: 'no match in kobload'}
						</li>
					{/each}
				</ul>
			</details>
		{/if}
	{/if}
	{#snippet footer()}
		<button type="button" class="btn btn-ghost" onclick={onClose}>
			{result ? 'Done' : 'Cancel'}
		</button>
		{#if !result}
			<button type="button" class="btn btn-primary" disabled={busy || !chosen.length} onclick={go}>
				{busy ? 'Moving…' : `Move ${chosen.length} ${chosen.length === 1 ? 'site' : 'sites'}`}
			</button>
		{/if}
	{/snippet}
</Modal>

<style>
	.sum {
		margin: 0 0 12px;
		color: var(--text-md);
		font-size: var(--fs-sm);
	}
	.scroll {
		overflow-x: auto;
		border: 1px solid var(--line-soft);
		border-radius: var(--r2);
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--fs-sm);
	}
	th,
	td {
		padding: 8px 12px;
		text-align: left;
		border-top: 1px solid var(--line-soft);
		white-space: nowrap;
	}
	th {
		border-top: 0;
		color: var(--text-lo);
		font-weight: 600;
	}
	.dim td {
		color: var(--text-lo);
	}
	details {
		margin-top: 16px;
		font-size: var(--fs-sm);
	}
	summary {
		min-height: var(--hit);
		display: flex;
		align-items: center;
		cursor: pointer;
		font-weight: 600;
	}
	ul {
		margin: 0;
		padding-left: 20px;
		color: var(--text-md);
	}
	.error {
		color: var(--err);
	}
</style>
