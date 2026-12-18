<script lang="ts">
	import { goto } from '$app/navigation';
	import { BarChart } from '@koblibs/ui';
	import type { Overview } from '#lib/api/types.js';
	import { link } from '#lib/shell/link.js';
	import { dayBars, dayTotals } from './home.js';

	let { days }: { days: Overview['days'] } = $props();
</script>

<section class="card" aria-labelledby="days-h">
	<header>
		<h2 id="days-h">Downloaded, last {days.length} days</h2>
		<span class="tot">{dayTotals(days)}</span>
	</header>
	<BarChart
		bars={dayBars(days)}
		label="Downloaded and streamed per day"
		name="Downloaded"
		stackName="Streamed"
		onselect={(_, i) => goto(link('/downloads', { day: days[i].date }))}
	/>
	{#if days.some((d) => d.failed)}
		<p class="note">
			<span class="dot" aria-hidden="true"></span>A red dot marks a day with a failed download.
			Click a day to see it.
		</p>
	{:else}
		<p class="note">Click a day to see what came in.</p>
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
		justify-content: space-between;
		gap: 8px;
		margin-bottom: 16px;
	}
	h2 {
		margin: 0;
		font-size: var(--fs-md, 1rem);
	}
	.tot {
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.note {
		display: flex;
		align-items: center;
		gap: 8px;
		margin: 12px 0 0;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--err);
	}
</style>
