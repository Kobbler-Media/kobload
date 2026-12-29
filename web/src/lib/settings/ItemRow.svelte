<script lang="ts">
	import type { Snippet } from 'svelte';
	import { StatusPill, type Tone } from '@koblibs/ui';

	let {
		title,
		sub = '',
		pill,
		dim = false,
		onopen,
		lead,
		children
	}: {
		title: string;
		sub?: string;
		pill?: { label: string; tone: Tone };
		dim?: boolean;
		/** Makes the text a button that opens the item's editor. */
		onopen?: () => void;
		lead?: Snippet;
		/** Actions at the end of the row. */
		children?: Snippet;
	} = $props();
</script>

<div class={['row', { dim }]}>
	{#if lead}{@render lead()}{/if}
	{#if onopen}
		<button type="button" class="text" onclick={onopen}>
			<span class="title">{title}</span>
			{#if sub}<span class="sub">{sub}</span>{/if}
		</button>
	{:else}
		<div class="text">
			<span class="title">{title}</span>
			{#if sub}<span class="sub">{sub}</span>{/if}
		</div>
	{/if}
	{#if pill}<span class="pill-at"><StatusPill {...pill} /></span>{/if}
	{#if children}<div class="end">{@render children()}</div>{/if}
</div>

<style>
	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 56px;
		padding: 8px 0;
		border-top: 1px solid var(--line-soft);
	}
	.row:first-child {
		border-top: 0;
	}
	.text {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 2px;
		text-align: left;
		min-height: var(--hit);
		justify-content: center;
	}
	.title {
		font-weight: 600;
		color: var(--text-hi);
		overflow-wrap: anywhere;
	}
	.sub {
		color: var(--text-lo);
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	button.text:hover .title {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.dim .title {
		color: var(--text-lo);
	}
	.end {
		display: flex;
		align-items: center;
		gap: 4px;
		flex: none;
	}
	.pill-at {
		flex: none;
	}
	@media (max-width: 720px) {
		.row {
			flex-wrap: wrap;
		}
		.pill-at {
			order: 3;
			flex-basis: 100%;
		}
	}
</style>
