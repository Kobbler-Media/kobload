<script lang="ts">
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import { StatusPill } from '@koblibs/ui';
	import type { StreamPlay } from '#lib/api/types.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import { route } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';
	import { formatRate } from '#lib/shell/speed.js';
	import { playedLine, speedLine, startedIn } from './streams.js';

	let { item }: { item: StreamPlay } = $props();
	const meta = $derived(
		[
			item.source,
			item.outcome === 'failed' && item.options_ranked
				? `${item.options_ranked} options`
				: item.quality
		]
			.filter(Boolean)
			.join(' · ')
	);
</script>

<a class="row" href={route('/streaming/[id]', { id: item.id })}>
	<KindTile kind={item.kind} />
	<span class="text">
		<span class="title">{item.title}</span>
		<span class="meta">{meta}</span>
		{#if item.reason}<span class={['reason', { bad: item.outcome === 'failed' }]}>
				{item.reason}
			</span>{/if}
		<span class="pill-under"><StatusPill {...pill(item.pill)} /></span>
	</span>
	<span class="when">
		{#if item.outcome !== 'failed'}<span>{startedIn(item.started_in_ms)}</span>{/if}
		<span class="small">
			{[speedLine(item, formatRate), playedLine(item)].filter(Boolean).join(' · ')}
		</span>
	</span>
	<span class="pill-side"><StatusPill {...pill(item.pill)} /></span>
	<ChevronRight size={18} aria-hidden="true" />
</a>

<style>
	.row {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto auto;
		align-items: center;
		gap: 14px;
		padding: 14px 0;
		border-top: 1px solid var(--line-soft);
		color: inherit;
	}
	.row:hover .title {
		color: var(--action);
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
	.meta,
	.reason {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.reason.bad {
		color: var(--err);
	}
	.when {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		font-size: var(--fs-sm);
		font-variant-numeric: tabular-nums;
	}
	.small {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.pill-under {
		display: none;
	}
	.row > :global(svg) {
		color: var(--text-lo);
	}
	@media (max-width: 720px) {
		.when,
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
	}
</style>
