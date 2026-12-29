<script lang="ts">
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import { StatTile, StatusPill } from '@koblibs/ui';
	import KindTile from '#lib/ui/KindTile.svelte';
	import Story from '#lib/downloads/Story.svelte';
	import { link } from '#lib/shell/link.js';
	import { formatRate } from '#lib/shell/speed.js';
	import { playedLine, speedStats, startedIn } from '#lib/streaming/streams.js';
	import { pill } from '#lib/ui/tone.js';

	let { data } = $props();
	const p = $derived(data.play);
	const numbers = $derived(
		[
			p.started_in_ms !== undefined
				? { value: `${(p.started_in_ms / 1000).toFixed(1)} s`, label: 'to start' }
				: null,
			p.options_ranked !== undefined
				? { value: String(p.options_ranked), label: 'options ranked' }
				: null,
			p.options_tried !== undefined ? { value: String(p.options_tried), label: 'tried' } : null,
			{ value: String(p.plays), label: p.plays === 1 ? 'play' : 'plays' },
			...speedStats(p, formatRate)
		].filter((n) => n !== null)
	);
</script>

<svelte:head><title>{p.title} · kobload</title></svelte:head>

<div class="page">
	<a class="back" href={link('/streaming')}>
		<ChevronLeft size={16} aria-hidden="true" /> Streaming
	</a>
	<header class="head">
		<KindTile kind={p.kind} size="lg" />
		<div class="what">
			<h1>{p.title}</h1>
			<p class="muted">
				{[p.source, p.quality, startedIn(p.started_in_ms), playedLine(p)]
					.filter(Boolean)
					.join(' · ')}
			</p>
		</div>
		<StatusPill {...pill(p.pill)} />
	</header>

	{#if p.reason}
		<p class={['reason', { bad: p.outcome === 'failed' }]}>{p.reason}</p>
	{/if}

	<div class="numbers">
		{#each numbers as n (n.label)}<StatTile value={n.value} label={n.label} />{/each}
	</div>

	<section class="card" aria-labelledby="story-h">
		<h2 id="story-h">What happened</h2>
		{#if p.steps.length}
			<Story steps={p.steps} />
		{:else}
			<p class="muted">No steps were recorded for this play.</p>
		{/if}
	</section>
</div>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		min-height: var(--hit);
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.head {
		display: flex;
		align-items: flex-start;
		gap: 20px;
		margin: 4px 0 24px;
	}
	.what {
		flex: 1;
		min-width: 0;
	}
	h1 {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.what p {
		margin: 6px 0 0;
	}
	.reason {
		padding: 16px 20px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
	}
	.reason.bad {
		border-color: color-mix(in srgb, var(--err) 55%, var(--line));
		background: color-mix(in srgb, var(--err) 8%, var(--elev1));
	}
	.numbers {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
		gap: 16px;
		margin-bottom: 24px;
	}
	.card {
		padding: 24px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
	}
	h2 {
		margin: 0 0 12px;
		font-size: var(--fs-md, 1rem);
	}
	@media (max-width: 720px) {
		.head {
			flex-wrap: wrap;
		}
		.numbers {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 10px;
		}
		.card {
			padding: 18px 14px;
		}
	}
</style>
