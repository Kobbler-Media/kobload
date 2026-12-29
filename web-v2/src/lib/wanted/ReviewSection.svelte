<script lang="ts">
	import { tick, untrack } from 'svelte';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import type { ReviewItem } from '#lib/api/review.js';
	import MissedCard from './MissedCard.svelte';
	import NotSureCard from './NotSureCard.svelte';

	let {
		title,
		sub,
		items,
		focus = null,
		folded = false,
		onchange
	}: {
		title: string;
		sub: string;
		items: ReviewItem[];
		/** The item a link asked for: opened and scrolled to. */
		focus?: string | null;
		/** Starts closed, for things that can wait. */
		folded?: boolean;
		onchange: () => void;
	} = $props();

	let section = $state<HTMLDetailsElement>();
	const focused = $derived(!!focus && items.some((i) => i.id === focus));
	let open = $state(untrack(() => !folded));

	$effect(() => {
		if (!focused) return;
		open = true;
		void tick().then(() =>
			section?.querySelector(`[data-item="${focus}"]`)?.scrollIntoView({ block: 'center' })
		);
	});
</script>

{#if items.length}
	<details class="look" bind:this={section} bind:open>
		<summary>
			<h2>{title} <span class="n">{items.length}</span></h2>
			<p class="muted">{sub}</p>
			<ChevronDown size={18} aria-hidden="true" />
		</summary>
		{#if open}
			<div class="grid">
				{#each items as item (item.id)}
					<div data-item={item.id}>
						{#if item.kind === 'doubtful'}
							<NotSureCard {item} {onchange} />
						{:else}
							<MissedCard {item} {onchange} />
						{/if}
					</div>
				{/each}
			</div>
		{/if}
	</details>
{/if}

<style>
	.look {
		margin-block: var(--s5);
	}
	summary {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--s1) var(--s3);
		min-height: var(--hit);
		cursor: pointer;
		list-style: none;
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary :global(svg) {
		color: var(--text-lo);
		transition: transform 0.15s;
	}
	[open] > summary :global(svg) {
		transform: rotate(180deg);
	}
	h2 {
		font-size: var(--fs-lg);
	}
	.n {
		color: var(--text-lo);
		font-weight: 500;
	}
	summary p {
		flex: 1;
		font-size: var(--fs-sm);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 440px), 1fr));
		gap: var(--s4);
		align-items: start;
		margin-top: var(--s3);
	}
</style>
