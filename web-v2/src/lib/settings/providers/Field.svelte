<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		label,
		help,
		forId,
		wide = false,
		children
	}: {
		label: string;
		help?: string | Snippet;
		forId?: string;
		wide?: boolean;
		children: Snippet;
	} = $props();
</script>

<div class={['field', { wide }]}>
	{#if forId}<label class="label" for={forId}>{label}</label>{:else}<span class="label">
			{label}
		</span>{/if}
	{@render children()}
	{#if typeof help === 'string'}<p class="help">{help}</p>{:else if help}<p class="help">
			{@render help()}
		</p>{/if}
</div>

<style>
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}
	.wide {
		grid-column: 1 / -1;
	}
	.label {
		font-size: var(--fs-sm);
		font-weight: 600;
		color: var(--text-md);
	}
	.help {
		margin: 0;
		font-size: var(--fs-xs);
		color: var(--text-lo);
		line-height: 1.45;
	}
	.help :global(a) {
		color: var(--action);
		font-weight: 600;
	}
</style>
