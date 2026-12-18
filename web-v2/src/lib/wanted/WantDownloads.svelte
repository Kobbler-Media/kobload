<script lang="ts">
	import { StatusPill } from '@koblibs/ui';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import { route } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';
	import Card from './Card.svelte';
	import type { WantDownload } from './match.js';

	let { downloads }: { downloads: WantDownload[] } = $props();
</script>

{#if downloads.length}
	<Card>
		<h2>Downloads for this</h2>
		<ul>
			{#each downloads as d (d.id)}
				<li>
					<a href={route('/downloads/[id]', { id: d.id })}>
						<span class="txt">
							<span class="title">{d.title}</span>
							<span class="muted sub">{d.sub}</span>
						</span>
						{#if d.pill}<StatusPill {...pill(d.pill)} />{/if}
						<ChevronRight size={16} aria-hidden="true" />
					</a>
				</li>
			{/each}
		</ul>
	</Card>
{/if}

<style>
	h2 {
		font-size: var(--fs-md);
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
		gap: var(--s3);
		min-height: 56px;
		padding: var(--s2) 0;
	}
	a:hover .title {
		text-decoration: underline;
	}
	.txt {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.title {
		font-weight: 600;
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.sub {
		font-size: var(--fs-xs);
	}
	@media (max-width: 720px) {
		a {
			flex-wrap: wrap;
		}
	}
</style>
