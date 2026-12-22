<script lang="ts">
	import { page } from '$app/state';
	import { counts } from '#lib/state/counts.svelte.js';
	import { activeHref, routePath } from './active.js';
	import BrandMark from './BrandMark.svelte';
	import { link } from './link.js';
	import { footNav, mainNav, type NavItem } from './nav.js';

	const active = $derived(
		activeHref(
			routePath(page.route.id),
			[...mainNav, ...footNav].map((i) => i.href)
		)
	);
</script>

{#snippet item(i: NavItem)}
	<a
		href={link(i.href)}
		class={['nav', { on: active === i.href }]}
		aria-current={active === i.href ? 'page' : undefined}
		title={i.label}
	>
		<i.icon size={20} strokeWidth={1.8} aria-hidden="true" />
		<span class="label">{i.label}</span>
		{#if i.counted && counts.wanted}
			<span class="count" aria-label="{counts.wanted} could use a look">
				{counts.wanted > 99 ? '99+' : counts.wanted}
			</span>
		{/if}
	</a>
{/snippet}

<nav class="sidebar" aria-label="Main">
	<a class="brand" href={link('/')} aria-label="kobload home">
		<BrandMark />
		<span class="label">kobload</span>
	</a>
	{#each mainNav as i (i.href)}{@render item(i)}{/each}
	<div class="foot">
		{#each footNav as i (i.href)}{@render item(i)}{/each}
	</div>
</nav>

<style>
	.sidebar {
		position: fixed;
		inset: 0 auto 0 0;
		z-index: var(--z-nav);
		width: var(--sidebar-w);
		padding: 20px 12px;
		display: flex;
		flex-direction: column;
		gap: 2px;
		border-right: 1px solid var(--line-soft);
		background: var(--bg);
		overflow-y: auto;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 6px 12px 22px;
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 20px;
		letter-spacing: -0.02em;
	}
	.nav {
		position: relative;
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: var(--hit);
		padding: 0 12px;
		border-radius: var(--r2);
		color: var(--text-md);
		font-weight: 550;
	}
	.nav:hover {
		background: var(--elev1);
		color: var(--text-hi);
	}
	.nav.on {
		background: var(--elev2);
		color: var(--text-hi);
	}
	.count {
		margin-left: auto;
		min-width: 22px;
		height: 22px;
		padding: 0 7px;
		border-radius: var(--pill);
		background: var(--action);
		color: var(--on-action);
		font-size: var(--fs-xs);
		font-weight: 700;
		display: grid;
		place-items: center;
	}
	.foot {
		margin-top: auto;
		padding-top: 10px;
		border-top: 1px solid var(--line-soft);
		display: flex;
		flex-direction: column;
		gap: 2px;
	}

	@media (max-width: 1100px) {
		.sidebar {
			width: var(--sidebar-w-collapsed);
			align-items: center;
		}
		.label {
			display: none;
		}
		.brand {
			padding: 6px 0 22px;
		}
		.nav {
			width: 48px;
			padding: 0;
			justify-content: center;
		}
		.count {
			position: absolute;
			top: 2px;
			right: 0;
			min-width: 18px;
			height: 18px;
			padding: 0 5px;
		}
		.foot {
			align-self: stretch;
			align-items: center;
		}
	}
	@media (max-width: 720px) {
		.sidebar {
			display: none;
		}
	}
</style>
