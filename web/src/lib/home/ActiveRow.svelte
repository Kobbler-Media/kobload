<script lang="ts">
	import { formatBytes, Sparkline, StatusPill, toasts } from '@koblibs/ui';
	import { resumeOne } from '#lib/api/downloads.js';
	import type { DownloadListItem } from '#lib/api/types.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import { duration, rowMeta, rowPill, rowSize, rowTitle } from '#lib/downloads/rows.js';
	import { route } from '#lib/shell/link.js';
	import { formatRate } from '#lib/shell/speed.js';
	import { pill } from '#lib/ui/tone.js';

	let { item, paused = false }: { item: DownloadListItem; paused?: boolean } = $props();

	const downloading = $derived(
		item.status === 'downloading' || (paused && item.progress !== null && item.progress > 0)
	);
	const size = $derived(rowSize(item));
	const done = $derived(
		size && item.progress !== null
			? `${formatBytes(size * item.progress)} of ${formatBytes(size)}`
			: ''
	);
	const live = $derived(item.speed?.live_bps ?? item.client_progress?.download_rate);
	let busy = $state(false);

	async function resume() {
		busy = true;
		try {
			await resumeOne(item.id);
			toasts.show(`Resumed ${rowTitle(item)}`);
		} catch (e) {
			toasts.error("Couldn't resume it", e);
		} finally {
			busy = false;
		}
	}
</script>

<div class="row">
	<KindTile kind={item.kind} />
	<div class="body">
		<div class="top">
			<a class="title" href={route('/downloads/[id]', { id: item.id })}>{rowTitle(item)}</a>
			{#if paused && downloading}
				<button type="button" class="btn btn-quiet btn-sm" disabled={busy} onclick={resume}>
					Resume this one
				</button>
			{:else if downloading && live}
				<span class="rate">{formatRate(live)}</span>
			{:else}
				<StatusPill {...pill(rowPill(item))} />
			{/if}
		</div>
		<div class="sub">
			<span class="meta">
				{#if paused}
					{downloading && item.progress !== null
						? `Paused at ${Math.round(item.progress * 100)}%${done ? ` · ${done}` : ''}`
						: 'Waiting · starts when downloads resume'}
				{:else}
					{rowMeta(item)}
				{/if}
			</span>
			{#if !paused && downloading && item.eta_ms}<span class="eta">
					{duration(item.eta_ms)} left
				</span>{/if}
		</div>
		{#if downloading && item.progress !== null}
			<span class={['bar', { paused }]} aria-hidden="true">
				<span style="width: {Math.round(item.progress * 100)}%"></span>
			</span>
			{#if !paused}
				<div class="sub small">
					<span>{done}</span>
				</div>
				{#if item.speed && item.speed.spark.length > 1}
					<div class="spark">
						<Sparkline
							values={item.speed.spark}
							width="100%"
							height={44}
							label="Speed over the last minutes"
						/>
					</div>
				{/if}
			{/if}
		{/if}
	</div>
</div>

<style>
	.row {
		display: flex;
		gap: 14px;
		padding: 14px 0;
		border-top: 1px solid var(--line-soft);
	}
	.row:first-child {
		border-top: 0;
	}
	.body {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.top,
	.sub {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}
	.title {
		font-weight: 650;
		color: inherit;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		min-height: 28px;
		display: flex;
		align-items: center;
	}
	.rate {
		font-family: var(--font-display);
		font-weight: 700;
		font-size: var(--fs-xl, 1.4rem);
		color: var(--acc-down);
		white-space: nowrap;
	}
	.meta,
	.eta,
	.small {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.small {
		font-size: var(--fs-xs);
	}
	.bar {
		height: 4px;
		margin-top: 6px;
		border-radius: 2px;
		background: var(--progress-track);
		overflow: hidden;
	}
	.bar span {
		display: block;
		height: 100%;
		background: var(--acc-down);
	}
	.bar.paused span {
		background: var(--text-lo);
	}
	.spark {
		margin-top: 6px;
		color: var(--acc-down);
	}
</style>
