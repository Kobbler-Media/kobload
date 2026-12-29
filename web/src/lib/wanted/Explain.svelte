<script lang="ts">
	import type { Explanation } from '#lib/api/review.js';

	let { explanation }: { explanation: Explanation } = $props();

	const matched = $derived(
		explanation.matched.map(
			(m) =>
				`${m.slot} ${m.value}${m.alias ? ` (as "${m.alias}")` : ''}${m.weak ? ', loosely' : ''}`
		)
	);
</script>

<dl class="explain">
	{#if matched.length}<dt>Matched</dt>
		<dd>{matched.join(', ')}</dd>{/if}
	{#if explanation.unexplained.length}<dt>Couldn't place</dt>
		<dd>{explanation.unexplained.join(' ')}</dd>{/if}
	{#if explanation.contradictions.length}
		<dt>Says otherwise</dt>
		<dd>{explanation.contradictions.map((c) => `${c.slot} ${c.value}`).join(', ')}</dd>
	{/if}
</dl>

<style>
	.explain {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 4px var(--s3);
		margin: 0;
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		margin: 0;
		color: var(--text-md);
		overflow-wrap: anywhere;
	}
</style>
