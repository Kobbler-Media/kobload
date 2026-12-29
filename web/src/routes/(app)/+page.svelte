<script lang="ts">
	import Download from '@lucide/svelte/icons/download';
	import { onMount, untrack } from 'svelte';
	import { OVERVIEW_STREAM } from '#lib/api/overview.js';
	import type { Overview } from '#lib/api/types.js';
	import { pauseFromOverview } from '#lib/downloads/pause.js';
	import { pausing } from '#lib/downloads/pausing.svelte.js';
	import { dayOf } from '#lib/downloads/rows.js';
	import ConnectionStrip from '#lib/home/ConnectionStrip.svelte';
	import DaysCard from '#lib/home/DaysCard.svelte';
	import { dateLine, todayLine } from '#lib/home/home.js';
	import NeedsLook from '#lib/home/NeedsLook.svelte';
	import PausedBanner from '#lib/home/PausedBanner.svelte';
	import RightNow from '#lib/home/RightNow.svelte';
	import SpeedCard from '#lib/home/SpeedCard.svelte';
	import WhatHappened from '#lib/home/WhatHappened.svelte';
	import { link } from '#lib/shell/link.js';
	import { subscribe } from '#lib/state/events.svelte.js';

	let { data } = $props();

	let overview = $state<Overview>(untrack(() => data.overview));
	let speed = $state<Overview['speed']>(untrack(() => data.overview.speed));
	$effect.pre(() => {
		overview = data.overview;
		speed = data.overview.speed;
		pausing.state = pauseFromOverview(data.overview.paused);
	});

	const pause = $derived(pausing.state);
	const paused = $derived(!!pause?.paused);
	const active = $derived(overview.active);
	const queued = $derived(overview.queued);
	// Speed goes in whichever column is shorter.
	const lookItems = $derived(overview.needs_look.items.length);
	const today = dayOf({ created_at: new Date().toISOString() });

	const isOverviewEvent = (d: unknown): d is { type: 'overview'; overview: Overview } =>
		typeof d === 'object' && d !== null && (d as { type?: unknown }).type === 'overview';

	// The shell's live state keeps the pause in step with this stream.
	onMount(() =>
		subscribe(OVERVIEW_STREAM, (d) => {
			if (!isOverviewEvent(d)) return;
			overview = d.overview;
			// The stream sends today's speed; keep a range the user picked.
			if (speed.range === d.overview.speed.range) speed = d.overview.speed;
		})
	);
</script>

{#snippet speedCard()}
	<div class="speed"><SpeedCard {speed} onchange={(s) => (speed = s)} /></div>
{/snippet}

<svelte:head><title>Home · kobload</title></svelte:head>

<div class="page">
	{#if paused && pause}
		<PausedBanner {pause} waiting={active.length + queued.length} />
		<div class="gap"></div>
		<RightNow {active} {queued} paused={pause.paused} />
	{:else}
		<header class="page-head head">
			<div>
				<p class="date">{dateLine(new Date())}</p>
				<h1>{overview.headline}</h1>
				<p class="muted">{overview.sub}</p>
			</div>
			<a class="btn btn-quiet" href={link('/downloads')}>
				<Download size={18} aria-hidden="true" /> All downloads
			</a>
		</header>

		<div class="cols">
			<div class="col">
				<div class="now">
					<RightNow
						{active}
						{queued}
						streams={overview.streams}
						footer={todayLine(overview.days, today)}
					/>
				</div>
				<div class="happened"><WhatHappened recent={overview.recent} /></div>
				{#if lookItems}{@render speedCard()}{/if}
			</div>
			<div class="col">
				<NeedsLook look={overview.needs_look} />
				{#if overview.days.length}<DaysCard days={overview.days} />{/if}
				{#if !lookItems}{@render speedCard()}{/if}
			</div>
		</div>
		{#if overview.connections.length}<ConnectionStrip connections={overview.connections} />{/if}
	{/if}
</div>

<style>
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 16px;
		margin-bottom: 24px;
	}
	.head h1 {
		margin: 4px 0 6px;
	}
	.head p {
		margin: 0;
	}
	.date {
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	.gap {
		height: 24px;
	}
	/* Two stacks rather than rows, so a short card never leaves a gap beside a tall one. */
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.7fr) minmax(300px, 1fr);
		gap: 24px;
		align-items: start;
	}
	.col {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 24px;
	}
	.page > :global(.strip) {
		margin-top: 24px;
	}
	@media (max-width: 1100px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.col {
			display: contents;
		}
		.now {
			order: -1;
		}
		.speed {
			order: 1;
		}
		.happened {
			order: 2;
		}
	}
</style>
