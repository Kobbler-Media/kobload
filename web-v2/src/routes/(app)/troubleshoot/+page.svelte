<script lang="ts">
	import { toasts } from '@koblibs/ui';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import { diagnosticsBundle } from '#lib/api/health.js';
	import { saveBlob } from '#lib/troubleshoot/download.js';
	import HealthCard from '#lib/troubleshoot/HealthCard.svelte';
	import { loadHealth, type HealthResult } from '#lib/troubleshoot/loadHealth.js';
	import ReadName from '#lib/troubleshoot/ReadName.svelte';
	import Recording from '#lib/troubleshoot/Recording.svelte';
	import ToolTiles from '#lib/troubleshoot/ToolTiles.svelte';

	let { data } = $props();

	let fresh = $state<HealthResult | null>(null);
	const health = $derived(fresh ?? data.health);
	let checking = $state(false);
	let bundling = $state(false);

	async function recheck() {
		checking = true;
		fresh = await loadHealth();
		checking = false;
	}

	async function bugReport() {
		bundling = true;
		try {
			saveBlob(
				await diagnosticsBundle(),
				`kobload-bug-report-${new Date().toISOString().slice(0, 10)}.zip`
			);
		} catch (e) {
			toasts.error("Couldn't make the bug report", e);
		} finally {
			bundling = false;
		}
	}
</script>

<svelte:head><title>Troubleshoot · kobload</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div class="text">
			<h1>Troubleshoot</h1>
			<p class="muted">
				If something isn't working, start here. Looking is always safe; anything that changes things
				asks first.
			</p>
		</div>
		<div class="actions">
			<button class="btn btn-ghost" onclick={bugReport} disabled={bundling}>
				{bundling ? 'Making it…' : 'Save a bug report'}
			</button>
			<button class="btn btn-primary" onclick={recheck} disabled={checking}>
				<RefreshCw size={18} aria-hidden="true" />
				{checking ? 'Checking…' : 'Check everything again'}
			</button>
		</div>
	</header>

	<div class="grid">
		<HealthCard result={health} onchanged={recheck} />
		<div class="side">
			<ReadName />
			<Recording settings={data.logging} />
		</div>
	</div>

	<ToolTiles dev={data.devMode} />
</div>

<style>
	.text {
		flex: 1 1 320px;
	}
	.text p {
		margin-top: 6px;
		max-width: 70ch;
	}
	.actions {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 380px);
		gap: 24px;
		align-items: start;
		margin-bottom: 40px;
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
</style>
