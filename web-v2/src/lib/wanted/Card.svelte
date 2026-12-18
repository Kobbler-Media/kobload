<script lang="ts">
	import type { Snippet } from 'svelte';

	let { children }: { children: Snippet } = $props();
</script>

<article class="card">{@render children()}</article>

<style>
	.card {
		display: flex;
		flex-direction: column;
		gap: var(--s3);
		min-width: 0;
		padding: var(--s4);
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
	}
	.card :global(.body) {
		color: var(--text-md);
		line-height: 1.5;
	}
	.card :global(.actions) {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--s2);
	}
	.card :global(.actions .end) {
		margin-left: auto;
	}
	.card :global(.link) {
		align-self: flex-start;
		position: relative;
		min-height: 32px;
		color: var(--action);
		font-weight: 600;
		font-size: var(--fs-sm);
	}
	.card :global(.link::after) {
		content: '';
		position: absolute;
		inset: -6px 0;
	}
</style>
