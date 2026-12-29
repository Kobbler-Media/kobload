<script lang="ts">
	import Download from '@lucide/svelte/icons/download';
	import Clock from '@lucide/svelte/icons/clock';
	import { pausing } from '#lib/downloads/pausing.svelte.js';
	import { live } from '#lib/state/live.svelte.js';
	import { link } from './link.js';
	import { formatRate } from './speed.js';

	const s = $derived(live.speed);
	/* Paused by the user (shared with every pause control) or by the engine for disk space. */
	const byUser = $derived(!!pausing.state?.paused);
</script>

{#if byUser || s.paused}
	<a
		class="speed paused"
		href={byUser ? link('/downloads') : link('/troubleshoot/usenet')}
		aria-label="Downloads paused"
	>
		<Clock size={16} aria-hidden="true" /> Paused
	</a>
{:else if s.bps > 0}
	<a
		class="speed"
		href={link('/troubleshoot/usenet')}
		aria-label="Downloading at {formatRate(s.bps)}"
	>
		<Download size={16} aria-hidden="true" />
		{formatRate(s.bps)}
	</a>
{/if}

<style>
	.speed {
		position: relative;
		display: inline-flex;
		align-items: center;
		gap: 8px;
		height: 36px;
		padding: 0 14px;
		border-radius: var(--pill);
		background: color-mix(in srgb, var(--acc-down) 14%, transparent);
		color: var(--acc-down);
		font-weight: 650;
		font-size: var(--fs-sm);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.speed::after {
		content: '';
		position: absolute;
		inset: -4px 0;
	}
	.paused {
		background: color-mix(in srgb, var(--warn) 14%, transparent);
		color: var(--warn);
	}
</style>
