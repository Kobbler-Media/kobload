<script lang="ts">
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import { longpress, Sparkline, StatusPill } from '@koblibs/ui';
	import type { DownloadListItem } from '#lib/api/types.js';
	import { route } from '#lib/shell/link.js';
	import { formatRate } from '#lib/shell/speed.js';
	import { pill, toTone } from '#lib/ui/tone.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import { duration, rowMeta, rowPill, rowTitle } from './rows.js';

	let {
		item,
		selecting = false,
		selected = false,
		onselect
	}: {
		item: DownloadListItem;
		selecting?: boolean;
		selected?: boolean;
		/** Toggles this row; a long press starts selecting. */
		onselect?: (id: string) => void;
	} = $props();

	const p = $derived(rowPill(item));
	const downloading = $derived(item.status === 'downloading');
	const replaced = $derived(!!item.related?.replaced_by);
	const live = $derived(item.speed?.live_bps ?? item.client_progress?.download_rate);
	const noteTone = $derived(item.note ? toTone(item.note.tone) : 'quiet');
</script>

{#snippet body()}
	<KindTile kind={item.kind} dim={replaced} />
	<span class="text">
		<span class="title">{rowTitle(item)}</span>
		<span class="meta">{rowMeta(item)}</span>
		{#if item.note}
			<span class="note tone-{noteTone}">{item.note.text}</span>
		{:else if item.error && item.status === 'failed'}
			<span class="note tone-bad">{item.error}</span>
		{/if}
		{#if downloading && item.progress !== null}
			<span class="bar" aria-hidden="true">
				<span style="width: {Math.round(item.progress * 100)}%"></span>
			</span>
		{/if}
		<span class="pill-under"><StatusPill {...pill(p)} /></span>
	</span>
	<span class="spark">
		{#if item.speed && item.speed.spark.length > 1}<Sparkline
				values={item.speed.spark}
				width="110px"
			/>{/if}
	</span>
	<span class="stats">
		{#if downloading && live}
			<span class="big">{formatRate(live)}</span>
			{#if item.eta_ms}<span class="small">{duration(item.eta_ms)} left</span>{/if}
		{:else if item.related?.repeats && item.related.repeats > 1}
			<span class="big">{item.related.repeats} copies</span>
		{:else if item.speed?.avg_bps}
			<span class="big">{formatRate(item.speed.avg_bps)} avg</span>
			{#if item.duration_ms}<span class="small">{duration(item.duration_ms)}</span>{/if}
		{/if}
	</span>
	<span class="pill-side"><StatusPill {...pill(p)} /></span>
{/snippet}

{#if selecting}
	<label class={['row', { replaced }]}>
		<input
			type="checkbox"
			class="check"
			checked={selected}
			onchange={() => onselect?.(item.id)}
			aria-label="Select {rowTitle(item)}"
		/>
		{@render body()}
	</label>
{:else}
	<a
		class={['row', { replaced }]}
		href={route('/downloads/[id]', { id: item.id })}
		{@attach longpress(() => onselect?.(item.id))}
	>
		{@render body()}
		<ChevronRight size={18} class="chev" aria-hidden="true" />
	</a>
{/if}

<style>
	.row {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto auto auto;
		align-items: center;
		gap: 14px;
		padding: 14px 0;
		min-height: var(--hit);
		border-top: 1px solid var(--line-soft);
		color: inherit;
		cursor: pointer;
	}
	label.row {
		grid-template-columns: auto auto minmax(0, 1fr) auto auto auto;
	}
	.row:hover .title {
		color: var(--action);
	}
	.check {
		width: 20px;
		height: 20px;
		accent-color: var(--action);
	}
	.text {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}
	.title {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.meta {
		font-size: var(--fs-sm);
		color: var(--text-lo);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.note {
		font-size: var(--fs-sm);
	}
	.tone-warn {
		color: var(--warn);
	}
	.tone-bad {
		color: var(--err);
	}
	.tone-ok,
	.tone-quiet,
	.tone-want,
	.tone-busy {
		color: var(--text-lo);
	}
	.replaced .title,
	.replaced .meta {
		color: var(--text-xlo);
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
	.spark {
		width: 110px;
		color: var(--acc-down);
	}
	.stats {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		min-width: 110px;
		font-variant-numeric: tabular-nums;
	}
	.big {
		font-size: var(--fs-sm);
	}
	.small {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.pill-under {
		display: none;
	}
	.row :global(.chev) {
		color: var(--text-lo);
	}
	@media (max-width: 1100px) {
		.spark {
			display: none;
		}
		.row {
			grid-template-columns: auto minmax(0, 1fr) auto auto auto;
		}
		label.row {
			grid-template-columns: auto auto minmax(0, 1fr) auto auto;
		}
	}
	@media (max-width: 720px) {
		.stats,
		.pill-side {
			display: none;
		}
		.pill-under {
			display: block;
			margin-top: 6px;
		}
		.row {
			grid-template-columns: auto minmax(0, 1fr) auto;
			align-items: start;
		}
		label.row {
			grid-template-columns: auto auto minmax(0, 1fr);
		}
	}
</style>
