<script lang="ts">
	import { AreaChart, Segmented, StatTile, toasts } from '@koblibs/ui';
	import { getOverview } from '#lib/api/overview.js';
	import type { Overview, SpeedRange } from '#lib/api/types.js';
	import { formatRate, hasSeries } from '#lib/shell/speed.js';
	import { minutes, speedLabels } from './home.js';

	let { speed, onchange }: { speed: Overview['speed']; onchange: (s: Overview['speed']) => void } =
		$props();

	const RANGES = [
		{ value: 'today', label: 'Today' },
		{ value: '7d', label: '7 days' },
		{ value: '30d', label: '30 days' }
	];
	const rate = (bps: number) => formatRate(bps).split(' ');
	const avg = $derived(rate(speed.avg_bps));
	const peak = $derived(rate(speed.peak_bps));
	const time = $derived(minutes(speed.active_minutes));
	// A quiet download curve while something streams would read as kobload sitting idle.
	const streamed = $derived(hasSeries(speed.streams));
	const streamAvg = $derived(rate(speed.streams.avg_bps));

	async function pick(range: string) {
		try {
			onchange((await getOverview(range as SpeedRange)).speed);
		} catch (e) {
			toasts.error("Couldn't load that range", e);
		}
	}
</script>

<section class="card" aria-labelledby="speed-h">
	<header>
		<h2 id="speed-h">Speed</h2>
		<Segmented label="Range" options={RANGES} value={speed.range} onchange={pick} />
	</header>
	<div class="nums">
		<StatTile plain value={avg[0]} unit={avg[1]} label="Average while downloading" />
		<StatTile plain value={peak[0]} unit={peak[1]} label="Fastest" />
		<StatTile plain value={time.value} unit={time.unit} label="Spent downloading" />
		{#if streamed}<StatTile
				plain
				value={streamAvg[0]}
				unit={streamAvg[1]}
				label="Average while streaming"
			/>{/if}
	</div>
	{#if speed.curve.length > 1}
		<AreaChart
			values={speed.curve}
			name="Downloads"
			series={streamed
				? [{ values: speed.streams.curve, name: 'Streams', color: 'var(--acc-live)' }]
				: []}
			label={streamed ? 'Download and stream speed' : 'Download speed'}
			height={96}
			labels={speedLabels(speed.range, new Date())}
		/>
	{/if}
</section>

<style>
	.card {
		padding: 20px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		min-width: 0;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
	}
	h2 {
		margin: 0;
		font-size: var(--fs-md, 1rem);
	}
	.nums {
		display: flex;
		flex-wrap: wrap;
		gap: 16px 32px;
		margin: 16px 0;
	}
</style>
