<script lang="ts">
	import type { Component } from 'svelte';
	import Cloud from '@lucide/svelte/icons/cloud';
	import Globe from '@lucide/svelte/icons/globe';
	import Link from '@lucide/svelte/icons/link';
	import Server from '@lucide/svelte/icons/server';
	import { StatusPill } from '@koblibs/ui';
	import type { Overview } from '#lib/api/types.js';
	import { appPath } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';

	let { connections }: { connections: Overview['connections'] } = $props();

	const AREAS: Record<string, { name: string; icon: Component }> = {
		usenet: { name: 'Usenet', icon: Server },
		sources: { name: 'Sources', icon: Globe },
		debrid: { name: 'Debrid', icon: Cloud },
		kobbler: { name: 'Kobbler', icon: Link }
	};
</script>

<nav class="strip" aria-label="Connections">
	{#each connections as c (c.area)}
		{const a = $derived(AREAS[c.area] ?? { name: c.area, icon: Link })}
		<a class="conn" href={appPath(c.href)}>
			<span class="top">
				<a.icon size={18} aria-hidden="true" /><strong>{a.name}</strong><StatusPill
					{...pill(c.pill)}
				/>
			</span>
			<span class="sum">{c.summary}</span>
		</a>
	{/each}
</nav>

<style>
	.strip {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
		gap: 16px;
	}
	.conn {
		display: flex;
		flex-direction: column;
		gap: 8px;
		padding: 16px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		color: inherit;
	}
	.conn:hover {
		border-color: var(--line);
	}
	.top {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	.top strong {
		flex: 1;
	}
	.sum {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
</style>
