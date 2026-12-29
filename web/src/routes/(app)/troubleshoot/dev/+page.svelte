<script lang="ts">
	import { untrack } from 'svelte';
	import { Confirm, formatBytes, StatusPill, toasts } from '@koblibs/ui';
	import { deleteDevSnapshot, getDevSnapshot, saveDevSnapshot } from '#lib/api/tools.js';
	import { link } from '#lib/shell/link.js';
	import Panel from '#lib/troubleshoot/Panel.svelte';
	import { when } from '#lib/troubleshoot/time.js';
	import ToolHead from '#lib/troubleshoot/ToolHead.svelte';

	let { data } = $props();

	let snap = $state(untrack(() => data.snapshot));
	let saving = $state(false);
	let clearing = $state(false);

	async function save() {
		saving = true;
		try {
			const r = await saveDevSnapshot();
			snap = await getDevSnapshot();
			toasts.show(`Saved ${r.table_count} tables as the dev default.`);
		} catch (e) {
			toasts.error("Couldn't save the snapshot", e);
		} finally {
			saving = false;
		}
	}

	async function clear() {
		await deleteDevSnapshot();
		snap = await getDevSnapshot();
		clearing = false;
		toasts.show('Dev default cleared.');
	}
</script>

<div class="page">
	<ToolHead
		back={link('/troubleshoot')}
		title="Dev tools"
		sub="Only here while kobload runs in dev mode."
	>
		{#snippet actions()}
			<StatusPill label="Dev mode" tone="warn" />
		{/snippet}
	</ToolHead>

	<Panel title="Dev snapshot">
		<p>
			{#if snap.exists}
				A snapshot of {snap.size ? formatBytes(snap.size) : 'unknown size'}{snap.created_at
					? `, saved ${when(snap.created_at)}`
					: ''}. With DEV_AUTO_RESTORE=1 kobload restores it on startup.
			{:else}
				No snapshot yet.
			{/if}
		</p>
		<div class="actions">
			<button class="btn btn-primary" disabled={saving} onclick={save}>
				{saving ? 'Saving…' : 'Save as dev default'}
			</button>
			{#if snap.exists}<button class="btn btn-danger" onclick={() => (clearing = true)}>
					Clear dev default…
				</button>{/if}
		</div>
		<h3>What gets saved</h3>
		<ul>
			<li>People and API keys</li>
			<li>Prowlarr connection</li>
			<li>Download apps</li>
			<li>Media types and rules</li>
			<li>Search sites and wants</li>
		</ul>
		<p class="note">Downloads, events and matches are left out.</p>
	</Panel>
</div>

{#if clearing}
	<Confirm
		title="Clear the dev default?"
		message="Nothing is restored on startup until you save another snapshot."
		confirmLabel="Clear"
		onConfirm={clear}
		onCancel={() => (clearing = false)}
	/>
{/if}

<style>
	p {
		color: var(--text-md);
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin: 16px 0 24px;
	}
	.note {
		margin-top: 12px;
		font-size: var(--fs-sm);
	}
	h3 {
		font-size: var(--fs-sm);
		font-weight: 650;
		margin-bottom: 8px;
	}
	ul {
		padding-left: 20px;
		color: var(--text-md);
		font-size: var(--fs-sm);
		display: grid;
		gap: 4px;
	}
</style>
