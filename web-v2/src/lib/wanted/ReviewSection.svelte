<script lang="ts">
	import type { ReviewItem } from '#lib/api/review.js';
	import MissedCard from './MissedCard.svelte';
	import NotSureCard from './NotSureCard.svelte';

	let { items, onchange }: { items: ReviewItem[]; onchange: () => void } = $props();
</script>

{#if items.length}
	<section class="look" aria-labelledby="look-h">
		<header>
			<h2 id="look-h">Could use a look <span class="n">{items.length}</span></h2>
			<p class="muted">Answer these and kobload learns for next time</p>
		</header>
		<div class="grid">
			{#each items as item (item.id)}
				{#if item.kind === 'doubtful'}
					<NotSureCard {item} {onchange} />
				{:else}
					<MissedCard {item} {onchange} />
				{/if}
			{/each}
		</div>
	</section>
{/if}

<style>
	.look {
		margin-bottom: var(--s6);
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		justify-content: space-between;
		gap: var(--s2) var(--s4);
		margin-bottom: var(--s3);
	}
	h2 {
		font-size: var(--fs-lg);
	}
	.n {
		color: var(--text-lo);
		font-weight: 500;
	}
	header p {
		font-size: var(--fs-sm);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 440px), 1fr));
		gap: var(--s4);
		align-items: start;
	}
</style>
