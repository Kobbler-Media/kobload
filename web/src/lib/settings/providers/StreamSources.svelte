<script lang="ts">
	import { Menu, SectionCard, toasts } from '@koblibs/ui';
	import {
		saveStreamSources,
		type StreamGroups,
		type StreamSource,
		type StreamSources
	} from '#lib/api/stream-sources.js';
	import {
		groupTitle,
		moveTo,
		placeOf,
		places,
		toSave,
		usenetNote,
		type Place
	} from './stream-sources.js';

	let {
		sources,
		onEdit
	}: {
		sources: StreamSources;
		/** Opens the indexer whose own setting keeps it out of streams. */
		onEdit: (indexerId: string) => void;
	} = $props();

	/** Further than a click wobbles. */
	const DRAG_FROM = 6;

	let shown = $derived(sources);
	let saved = $derived(sources);
	let menu = $state<string | null>(null);
	let held = $state<{ source: string; x: number; y: number } | null>(null);
	let over = $state<Place | null>(null);
	let pressed: { source: string; x: number; y: number } | null = null;
	let dragged = false;
	let zones = $state<HTMLElement>();

	async function store(body: StreamGroups) {
		try {
			shown = saved = await saveStreamSources(body);
		} catch (e) {
			shown = saved;
			toasts.error("Couldn't save the stream sources", e);
		}
	}

	function move(source: string, to: Place) {
		const next = moveTo(shown, source, to);
		if (next === shown) return;
		shown = next;
		void store(toSave(next));
	}

	function press(e: PointerEvent, s: StreamSource) {
		dragged = false;
		// A finger scrolls the page; it moves a source from the menu.
		if (e.button || e.pointerType === 'touch' || s.idle === 'not_for_streams') return;
		pressed = { source: s.source, x: e.clientX, y: e.clientY };
		(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
	}

	function drag(e: PointerEvent) {
		if (!pressed) return;
		const [x, y] = [e.clientX - pressed.x, e.clientY - pressed.y];
		if (!held && Math.hypot(x, y) < DRAG_FROM) return;
		dragged = true;
		menu = null;
		held = { source: pressed.source, x, y };
		const zone = [...(zones?.querySelectorAll<HTMLElement>('[data-place]') ?? [])].find((el) => {
			const box = el.getBoundingClientRect();
			return e.clientY >= box.top && e.clientY < box.bottom;
		});
		const place = zone?.dataset.place;
		over = place === undefined ? null : place === 'off' ? 'off' : Number(place);
	}

	function release() {
		if (held && over !== null) move(held.source, over);
		cancel();
	}

	function cancel() {
		pressed = held = over = null;
	}

	function click(e: MouseEvent, s: StreamSource) {
		// The click that ends a drag. One from the keyboard counts no presses.
		if (dragged && e.detail) return;
		if (s.idle === 'not_for_streams') onEdit(s.source.slice('site:'.length));
		else menu = menu === s.source ? null : s.source;
	}
</script>

{#snippet chip(s: StreamSource)}
	{const lifted = $derived(held?.source === s.source ? held : null)}
	<li>
		<button
			type="button"
			class={['source', { idle: s.idle, lifted }]}
			style:translate={lifted ? `${lifted.x}px ${lifted.y}px` : undefined}
			aria-haspopup={s.idle === 'not_for_streams' ? undefined : 'menu'}
			aria-expanded={s.idle === 'not_for_streams' ? undefined : menu === s.source}
			onpointerdown={(e) => press(e, s)}
			onpointermove={drag}
			onpointerup={release}
			onpointercancel={cancel}
			onclick={(e) => click(e, s)}
		>
			{s.name}
			{#if s.idle}
				<span class="why">{s.idle === 'disabled' ? 'indexer is off' : 'not for streams'}</span>
			{/if}
		</button>
		<Menu
			open={menu === s.source}
			onClose={() => (menu = null)}
			align="start"
			label="Move {s.name}"
			width="300px"
		>
			<div class="menu-label">Move {s.name} to</div>
			{#each places(shown).filter((p) => p.place !== placeOf(shown, s.source)) as p (p.place)}
				<button type="button" role="menuitem" onclick={() => move(s.source, p.place)}>
					{p.label}
				</button>
			{/each}
		</Menu>
	</li>
{/snippet}

<SectionCard
	id="stream-sources"
	title="Stream sources"
	help="Where kobload looks when you press play. Everything in a group is asked at the same time. Drag a source to another group, or press it to choose one."
>
	<div class="zones" bind:this={zones}>
		{#each shown.groups as group, at (at)}
			<section class={['zone', { over: over === at }]} data-place={at}>
				<h3 id="stream-group-{at}">{groupTitle(at)}</h3>
				<ul aria-labelledby="stream-group-{at}">
					{#each group as s (s.source)}{@render chip(s)}{/each}
				</ul>
				{#if usenetNote(shown, at)}
					<p>
						Usenet results don't count as found: the next group is asked unless a torrent turned up.
					</p>
				{/if}
			</section>
		{/each}
		{#if held}
			<section
				class={['zone', 'new', { over: over === shown.groups.length }]}
				data-place={shown.groups.length}
			>
				Drop here for a new group
			</section>
		{/if}
		<section class={['zone', 'off', { over: over === 'off' }]} data-place="off">
			<h3 id="stream-group-off">Off</h3>
			<ul aria-labelledby="stream-group-off">
				{#each shown.off as s (s.source)}{@render chip(s)}{:else}<li class="none">
						Nothing
					</li>{/each}
			</ul>
			{#if shown.off.some((s) => s.idle === 'not_for_streams')}
				<p>
					“Not for streams” means the site's own Streaming setting is Never. Press it to change
					that.
				</p>
			{/if}
		</section>
	</div>
	<div class="foot">
		<span>The best release is listed first, whichever group it came from.</span>
		<button
			type="button"
			class="btn btn-ghost btn-sm"
			onclick={() => store({ groups: [], off: [] })}
		>
			Back to the default
		</button>
	</div>
</SectionCard>

<style>
	.zones {
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	.zone {
		padding: 12px 14px;
		border: 1px solid var(--line-soft);
		border-radius: var(--r2);
	}
	.zone.over {
		border-color: var(--accent);
		background: var(--elev2);
	}
	.new {
		border-style: dashed;
		border-color: var(--line);
		text-align: center;
	}
	.off {
		border-style: dashed;
	}
	h3 {
		margin: 0 0 8px;
		font-size: var(--fs-sm);
		font-weight: 600;
		color: var(--text-md);
	}
	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		position: relative;
	}
	.source {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		min-height: 36px;
		padding: 0 14px;
		border-radius: var(--pill);
		background: var(--elev3);
		color: var(--text-hi);
		font-weight: 600;
		cursor: grab;
		user-select: none;
	}
	.off .source,
	.source.idle {
		background: transparent;
		box-shadow: inset 0 0 0 1px var(--line);
		color: var(--text-md);
	}
	.source.lifted {
		position: relative;
		z-index: 1;
		cursor: grabbing;
		box-shadow: var(--shadow-lift);
		background: var(--elev3);
	}
	.why {
		font-weight: 400;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.zone p,
	.none,
	.new,
	.foot {
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
	.zone p {
		margin: 8px 0 0;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 8px;
		margin-top: 12px;
	}
	@media (pointer: coarse) {
		.source {
			min-height: var(--hit);
		}
	}
</style>
