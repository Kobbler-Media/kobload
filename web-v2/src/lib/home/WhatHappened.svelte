<script lang="ts">
	import Check from '@lucide/svelte/icons/check';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import X from '@lucide/svelte/icons/x';
	import Clock from '@lucide/svelte/icons/clock';
	import { IconTile } from '@koblibs/ui';
	import type { Overview } from '#lib/api/types.js';
	import { clock } from '#lib/downloads/detail.js';
	import { dayLabel } from '#lib/downloads/rows.js';
	import { appPath, link } from '#lib/shell/link.js';
	import { toTone } from '#lib/ui/tone.js';
	import { recentGroups } from './home.js';

	let { recent }: { recent: Overview['recent'] } = $props();
	const groups = $derived(recentGroups(recent, (at) => dayLabel(at, new Date())));
</script>

<section class="card" aria-labelledby="happened-h">
	<header>
		<h2 id="happened-h">What happened</h2>
		<a href={link('/downloads')}>Full history</a>
	</header>
	{#if !recent.length}<p class="quiet">Nothing finished in the last few days.</p>{/if}
	{#each groups as g (g.label)}
		<h3>{g.label}</h3>
		{#each g.items as r, i (r.at + i)}
			{const tone = $derived(toTone(r.tone))}
			<a class="item" href={appPath(r.href)}>
				<IconTile size="sm" {tone}>
					{#if tone === 'ok'}<Check />{:else if tone === 'bad'}<X />{:else}<Clock />{/if}
				</IconTile>
				<time>{clock(r.at)}</time>
				<span class="text"><span class="t">{r.text}</span><span class="s">{r.sub}</span></span>
				<ChevronRight size={18} aria-hidden="true" />
			</a>
		{/each}
	{/each}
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
		justify-content: space-between;
		align-items: center;
	}
	header a {
		color: var(--action);
		font-weight: 600;
		font-size: var(--fs-sm);
	}
	h2 {
		margin: 0;
		font-size: var(--fs-md, 1rem);
	}
	h3 {
		margin: 20px 0 6px;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	.item {
		display: grid;
		grid-template-columns: auto auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 14px;
		min-height: 56px;
		padding: 8px 0;
		color: inherit;
		border-top: 1px solid var(--line-soft);
	}
	h3 + .item {
		border-top: 0;
	}
	time {
		font-weight: 600;
		font-variant-numeric: tabular-nums;
		color: var(--text-md);
	}
	.text {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}
	.s {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.quiet {
		color: var(--text-lo);
	}
	@media (max-width: 720px) {
		time {
			display: none;
		}
		.item {
			grid-template-columns: auto minmax(0, 1fr) auto;
		}
	}
</style>
