<script lang="ts">
	import type { Snippet } from 'svelte';
	import type { ResolvedPathname } from '$app/types';
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';

	let {
		back,
		backLabel = 'Troubleshoot',
		title,
		sub,
		actions
	}: {
		back: ResolvedPathname;
		backLabel?: string;
		title: string;
		sub?: string;
		actions?: Snippet;
	} = $props();
</script>

<svelte:head><title>{title} · kobload</title></svelte:head>

<a class="back" href={back}><ChevronLeft size={16} aria-hidden="true" /> {backLabel}</a>
<header class="page-head">
	<div class="text">
		<h1>{title}</h1>
		{#if sub}<p class="muted">{sub}</p>{/if}
	</div>
	{#if actions}<div class="actions">{@render actions()}</div>{/if}
</header>

<style>
	.back {
		position: relative;
		display: inline-flex;
		align-items: center;
		gap: 4px;
		font-size: var(--fs-sm);
		color: var(--text-lo);
		margin-bottom: 12px;
		min-height: 32px;
	}
	.back::after {
		content: '';
		position: absolute;
		inset: -6px -4px;
	}
	.back:hover {
		color: var(--text-hi);
	}
	.text {
		min-width: 0;
		flex: 1 1 320px;
	}
	.text p {
		margin-top: 6px;
		max-width: 70ch;
	}
	.actions {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}
</style>
