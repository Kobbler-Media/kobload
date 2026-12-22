<script lang="ts">
	import { formatAge, longpress, StatusPill } from '@koblibs/ui';
	import ChevronRight from '@lucide/svelte/icons/chevron-right';
	import type { Want } from '#lib/api/wanted.js';
	import { route } from '#lib/shell/link.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import { pill } from '#lib/ui/tone.js';
	import { wantKind, wantPill, wantSentence, wantTitle, wantWhat } from './want.js';

	let {
		want,
		rules,
		selecting,
		selected,
		ontoggle,
		onlongpress
	}: {
		want: Want;
		rules?: string;
		selecting: boolean;
		selected: boolean;
		ontoggle: () => void;
		onlongpress: () => void;
	} = $props();

	const kind = $derived(wantKind(want));
	const title = $derived(wantTitle(want));
	const checked = $derived(
		want.last_checked_at ? `checked ${formatAge(want.last_checked_at)}` : ''
	);
</script>

<li class={['row', { selected }]}>
	{#if selecting}
		<label class="check-hit">
			<input type="checkbox" checked={selected} onchange={ontoggle} aria-label="Select {title}" />
		</label>
	{/if}
	<a
		class="link"
		href={route('/wanted/[id]', { id: want.id })}
		{@attach longpress(onlongpress)}
		onclick={(e) => {
			if (!selecting) return;
			e.preventDefault();
			ontoggle();
		}}
	>
		<KindTile {kind} />
		<span class="what">
			<span class="title">{title}</span>
			<span class="sub muted">{wantWhat(want, rules)}</span>
		</span>
		<span class="sentence">{wantSentence(want)}</span>
		<span class="checked muted">{checked}</span>
		<span class="pill-slot"><StatusPill {...pill(wantPill(want))} /></span>
		<ChevronRight size={18} class="chev" aria-hidden="true" />
	</a>
</li>

<style>
	.row {
		display: flex;
		align-items: center;
		border-top: 1px solid var(--line-soft);
	}
	.row:first-child {
		border-top: 0;
	}
	.row.selected {
		background: color-mix(in srgb, var(--action) 8%, transparent);
	}
	.link {
		flex: 1;
		min-width: 0;
		display: grid;
		grid-template-columns: auto minmax(0, 1.1fr) minmax(0, 1.3fr) 120px auto auto;
		grid-template-areas: 'tile what sentence checked pill chev';
		align-items: center;
		gap: var(--s4);
		padding: var(--s3) var(--s4);
		min-height: 72px;
	}
	.link:hover {
		background: color-mix(in srgb, var(--text-hi) 4%, transparent);
	}
	.link > :global(:first-child) {
		grid-area: tile;
	}
	.what {
		grid-area: what;
		display: grid;
		min-width: 0;
	}
	.title {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sub {
		font-size: var(--fs-sm);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sentence {
		grid-area: sentence;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.checked {
		grid-area: checked;
		font-size: var(--fs-xs);
		text-align: right;
	}
	.pill-slot {
		grid-area: pill;
	}
	.link :global(.chev) {
		grid-area: chev;
		color: var(--text-lo);
	}
	@media (max-width: 1100px) {
		.link {
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			grid-template-areas: 'tile what pill chev' 'tile sentence sentence chev';
			row-gap: 4px;
		}
		.checked {
			display: none;
		}
	}
	@media (max-width: 720px) {
		.link {
			grid-template-columns: auto minmax(0, 1fr) auto;
			grid-template-areas: 'tile what chev' 'tile sentence chev' 'tile pill chev';
			align-items: start;
			padding: var(--s3);
			gap: 4px var(--s3);
		}
		.title,
		.sub {
			white-space: normal;
		}
		.link :global(.chev) {
			align-self: center;
		}
	}
</style>
