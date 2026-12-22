<script lang="ts">
	import type { Snippet } from 'svelte';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import { EmptyState, IconTile, StatusPill, UsageMeter } from '@koblibs/ui';
	import { appPath } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';
	import type { HubRow } from './hub.js';

	let {
		id,
		title,
		help,
		rows,
		empty,
		icon,
		action,
		dashed = false
	}: {
		id: string;
		title: string;
		help: string;
		rows: HubRow[];
		empty?: string;
		icon: Snippet;
		action?: Snippet;
		dashed?: boolean;
	} = $props();
</script>

<section class={['card', { dashed }]} id="section-{id}" aria-labelledby="hub-{id}">
	<header>
		<IconTile size="md">{@render icon()}</IconTile>
		<div class="head">
			<h2 id="hub-{id}">{title}</h2>
			<p>{help}</p>
		</div>
		{#if action}<div class="action">{@render action()}</div>{/if}
	</header>
	{#if rows.length}
		<ul>
			{#each rows as r (r.id)}
				<li>
					<a href={appPath(r.href)}>
						<span class="text">
							<span class="title">{r.title}</span>
							<span class="sub">{r.sub}</span>
						</span>
						{#if r.usage}<span class="usage">
								<UsageMeter
									used={r.usage.used}
									max={r.usage.max}
									label="{r.title}: searches today"
									unit="today"
								/>
							</span>{/if}
						{#if r.pill}<span class="pill-at"><StatusPill {...pill(r.pill)} /></span>{/if}
						<ChevronRight size={18} aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	{:else if empty}
		<EmptyState title={empty} />
	{/if}
</section>

<style>
	.card {
		padding: 20px clamp(16px, 2vw, 20px) 8px;
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		min-width: 0;
		scroll-margin-top: calc(var(--topbar-h) + 16px);
	}
	.dashed {
		border: 1px dashed color-mix(in srgb, var(--action) 45%, var(--line));
		background: color-mix(in srgb, var(--action) 3%, var(--elev1));
	}
	header {
		display: flex;
		align-items: flex-start;
		gap: 12px;
		margin-bottom: 8px;
	}
	.head {
		flex: 1;
		min-width: 0;
	}
	h2 {
		font-size: var(--fs-lg);
		margin: 0;
	}
	.head p {
		margin: 2px 0 0;
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
	.action {
		flex: none;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li + li {
		border-top: 1px solid var(--line-soft);
	}
	a {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 64px;
		padding: 10px 0;
		color: var(--text-lo);
	}
	a:hover .title {
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.text {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.title {
		font-weight: 600;
		color: var(--text-hi);
		overflow-wrap: anywhere;
	}
	.sub {
		font-size: var(--fs-sm);
		color: var(--text-lo);
		overflow-wrap: anywhere;
	}
	.usage {
		flex: none;
		width: 130px;
	}
	.pill-at {
		flex: none;
	}
	@media (max-width: 720px) {
		.usage {
			display: none;
		}
	}
</style>
