<script lang="ts">
	import type { Snippet } from 'svelte';

	let {
		title,
		aside,
		actions,
		children,
		id
	}: { title?: string; aside?: string; actions?: Snippet; children: Snippet; id?: string } =
		$props();
</script>

<section class="panel" aria-labelledby={title && id ? id : undefined}>
	{#if title || aside || actions}
		<header>
			{#if title}<h2 {id}>{title}</h2>{/if}
			{#if aside}<span class="aside">{aside}</span>{/if}
			{#if actions}<div class="actions">{@render actions()}</div>{/if}
		</header>
	{/if}
	{@render children()}
</section>

<style>
	.panel {
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		border-radius: var(--r3);
		padding: 20px 24px;
		min-width: 0;
	}
	header {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
		margin-bottom: 12px;
	}
	h2 {
		font-size: var(--fs-md);
		font-weight: 700;
		margin-right: auto;
	}
	.aside {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.actions {
		display: flex;
		gap: 8px;
		align-items: center;
	}
	@media (max-width: 720px) {
		.panel {
			padding: 16px;
		}
	}
</style>
