<script lang="ts">
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import { StatusPill } from '@koblibs/ui';
	import type { Overview } from '#lib/api/types.js';
	import { appPath, link } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';

	let { look }: { look: Overview['needs_look'] } = $props();
	const rest = $derived(look.total - look.items.length);
</script>

<section class="card" aria-labelledby="look-h">
	<header>
		<h2 id="look-h">Could use a look</h2>
		<a href={link('/wanted')}>Wanted</a>
	</header>
	{#if !look.items.length}
		<p class="quiet">Nothing needs you.</p>
	{/if}
	{#each look.items as it (it.id)}
		<article>
			<StatusPill {...pill(it.pill)} />
			<h3>{it.title}</h3>
			<p>{it.body}</p>
			<a class="btn btn-quiet btn-sm" href={appPath(it.action.href)}>{it.action.label}</a>
		</article>
	{/each}
	{#if rest > 0}
		<a class="more" href={link('/wanted')}>
			<span>And {rest} more</span><ChevronRight size={16} aria-hidden="true" />
		</a>
	{/if}
</section>

<style>
	.card {
		padding: 20px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	header a {
		color: var(--action);
		font-weight: 600;
		font-size: var(--fs-sm);
	}
	h2 {
		margin: 0;
		font-size: var(--fs-md, 1rem);
	}
	article {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
		gap: 6px;
		padding: 16px 0;
		border-bottom: 1px solid var(--line-soft);
	}
	h3 {
		margin: 4px 0 0;
		font-size: var(--fs-md, 1rem);
	}
	article p {
		margin: 0 0 6px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.quiet {
		color: var(--text-lo);
	}
	.more {
		display: flex;
		justify-content: space-between;
		align-items: center;
		min-height: var(--hit);
		margin-top: 8px;
		color: var(--text-md);
	}
</style>
