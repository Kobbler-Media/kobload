<script lang="ts">
	import Play from '@lucide/svelte/icons/play';
	import { IconTile, StatusPill } from '@koblibs/ui';
	import type { DownloadListItem, Overview } from '#lib/api/types.js';
	import PauseMenu from '#lib/downloads/PauseMenu.svelte';
	import ActiveRow from './ActiveRow.svelte';

	let {
		active,
		queued,
		streams = [],
		paused = false,
		footer
	}: {
		active: DownloadListItem[];
		queued: DownloadListItem[];
		streams?: Overview['streams'];
		paused?: boolean;
		footer?: string;
	} = $props();

	const sourceName = (s: string) =>
		s === 'usenet' ? 'usenet' : s === 'debrid' ? 'Real-Debrid' : s === 'torrent' ? 'a torrent' : s;
	const position = (ms?: number) => {
		if (!ms) return '';
		const m = Math.floor(ms / 60_000);
		return m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m in` : `${m}m in`;
	};
</script>

<section class="card" aria-labelledby="now-h">
	<header>
		<h2 id="now-h">Right now</h2>
		{#if paused}<StatusPill label="Paused" tone="warn" />{:else}<PauseMenu small />{/if}
	</header>
	{#if !active.length && !queued.length && !streams.length}
		<p class="quiet">Nothing is downloading or streaming.</p>
	{/if}
	{#each active as item (item.id)}<ActiveRow {item} {paused} />{/each}
	{#each queued as item (item.id)}<ActiveRow {item} {paused} />{/each}
	{#each streams as s, i (s.title + i)}
		<div class="stream">
			<IconTile tone="quiet"><Play /></IconTile>
			<div class="body">
				<strong>Kobbler is playing {s.title}</strong>
				<span class="meta">
					Streaming from {sourceName(s.source)}{position(s.position_ms)
						? ` · ${position(s.position_ms)}`
						: ''}
				</span>
			</div>
			<StatusPill label="Streaming" tone="busy" />
		</div>
	{/each}
	{#if footer}<p class="foot">{footer}</p>{/if}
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
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		margin-bottom: 8px;
	}
	h2 {
		margin: 0;
		font-size: var(--fs-md, 1rem);
	}
	.quiet {
		margin: 0 0 14px;
		color: var(--text-lo);
	}
	.stream {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 14px 0;
		border-top: 1px solid var(--line-soft);
	}
	.body {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.meta {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.foot {
		margin: 0;
		padding-top: 14px;
		border-top: 1px solid var(--line-soft);
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
</style>
