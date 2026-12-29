<script lang="ts">
	import type { Story } from '#lib/api/types.js';

	let {
		problem,
		onaction
	}: { problem: NonNullable<Story['problem']>; onaction: (action: string) => void } = $props();
</script>

<section class="problem" aria-label="What went wrong">
	<div>
		<h2>What went wrong</h2>
		<p class="what">{problem.what}</p>
	</div>
	<div>
		<h2>What we did about it</h2>
		<p>{problem.did}</p>
	</div>
	<div>
		<h2>What you can do</h2>
		<p>{problem.you_can}</p>
		{#if problem.actions.length}
			<div class="acts">
				{#each problem.actions as a (a.action)}
					<button type="button" class="btn btn-quiet btn-sm" onclick={() => onaction(a.action)}>
						{a.label}
					</button>
				{/each}
			</div>
		{/if}
	</div>
</section>

<style>
	.problem {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 24px;
		padding: 24px;
		border-radius: var(--r4);
		border: 1px solid color-mix(in srgb, var(--err) 55%, var(--line));
		background: color-mix(in srgb, var(--err) 8%, var(--elev1));
	}
	h2 {
		margin: 0 0 8px;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	div:first-child h2 {
		color: var(--err);
	}
	p {
		margin: 0;
		color: var(--text-md);
	}
	.what {
		font-weight: 600;
		color: var(--text-hi);
	}
	.acts {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 12px;
	}
	@media (max-width: 1100px) {
		.problem {
			grid-template-columns: 1fr;
			gap: 16px;
		}
	}
</style>
