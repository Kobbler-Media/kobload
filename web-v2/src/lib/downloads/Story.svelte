<script lang="ts">
	import type { Component } from 'svelte';
	import Check from '@lucide/svelte/icons/check';
	import CirclePause from '@lucide/svelte/icons/circle-pause';
	import Download from '@lucide/svelte/icons/download';
	import Eye from '@lucide/svelte/icons/eye';
	import Link from '@lucide/svelte/icons/link';
	import RefreshCw from '@lucide/svelte/icons/refresh-cw';
	import Search from '@lucide/svelte/icons/search';
	import X from '@lucide/svelte/icons/x';
	import { AreaChart, StoryStep, StoryTimeline } from '@koblibs/ui';
	import type { DownloadSpeed, StoryStep as Step, StoryStepKind } from '#lib/api/types.js';
	import { appPath } from '#lib/shell/link.js';
	import { formatRate } from '#lib/shell/speed.js';
	import { toTone } from '#lib/ui/tone.js';
	import { clock, sampleLabels } from './detail.js';

	let {
		steps,
		speed,
		label = 'What happened'
	}: {
		steps: Step[];
		speed?: DownloadSpeed & { samples: [number, number][] };
		label?: string;
	} = $props();

	const ICONS: Record<StoryStepKind, Component> = {
		asked: Link,
		picked: Search,
		downloaded: Download,
		checked: Eye,
		handed: Link,
		imported: Check,
		turned_down: X,
		retried: RefreshCw,
		tidied: Check,
		paused: CirclePause,
		cancelled: X
	};
	const samples = $derived(speed?.samples ?? []);
</script>

<StoryTimeline {label}>
	{#each steps as s, i (s.event_ids.join() + i)}
		{const Icon = $derived(ICONS[s.kind] ?? Check)}
		<StoryStep title={s.title} time={clock(s.at)} tone={toTone(s.tone)}>
			{#snippet icon()}<Icon size={15} />{/snippet}
			{#if s.body}<p class="body">{s.body}</p>{/if}
			{#if s.chips?.length}
				<ul class="chips">
					{#each s.chips as c (c.label)}<li class="chip tone-{c.tone ? toTone(c.tone) : 'quiet'}">
							{c.label}
						</li>{/each}
				</ul>
			{/if}
			{#if s.kind === 'downloaded' && samples.length > 1}
				<figure class="speed">
					<figcaption>
						<span>Speed</span>
						{#if speed?.avg_bps}<span>
								<b>{formatRate(speed.avg_bps)}</b> average{#if speed.peak_bps}, {formatRate(
										speed.peak_bps
									)} peak{/if}
							</span>{/if}
					</figcaption>
					<AreaChart
						values={samples.map((p) => p[1])}
						label="Download speed over time"
						height={96}
						labels={sampleLabels(samples)}
					/>
				</figure>
			{/if}
			{#if s.links?.length}
				<p class="links">
					{#each s.links as l (l.href)}<a href={appPath(l.href)}>{l.label}</a>{/each}
				</p>
			{/if}
		</StoryStep>
	{/each}
</StoryTimeline>

<style>
	.body {
		margin: 0;
		color: var(--text-md);
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin: 10px 0 0;
		padding: 0;
		list-style: none;
	}
	.chip {
		padding: 3px 10px;
		border-radius: var(--r1);
		background: var(--elev2);
		font-size: var(--fs-xs);
		font-weight: 600;
		color: var(--text-md);
	}
	.tone-ok {
		color: var(--ok);
	}
	.tone-warn {
		color: var(--warn);
	}
	.tone-bad {
		color: var(--err);
	}
	.tone-busy {
		color: var(--acc-down);
	}
	.speed {
		margin: 12px 0 0;
		padding: 14px 16px;
		border-radius: var(--r3);
		border: 1px solid var(--line-soft);
		background: var(--bg);
	}
	figcaption {
		display: flex;
		justify-content: space-between;
		gap: 8px;
		margin-bottom: 8px;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	figcaption b {
		color: var(--acc-down);
	}
	.links {
		display: flex;
		flex-wrap: wrap;
		gap: 16px;
		margin: 10px 0 0;
	}
	.links a {
		color: var(--action);
		font-weight: 600;
		font-size: var(--fs-sm);
	}
</style>
