<script lang="ts">
	import { SectionCard, Switch, toasts } from '@koblibs/ui';
	import {
		saveStreamSources,
		type StreamSource,
		type StreamSourceRow,
		type When
	} from '#lib/api/stream-sources.js';
	import { choices, moveRow, sourceHelp, toSave } from './stream-sources.js';

	let { sources }: { sources: StreamSource[] } = $props();

	let rows = $derived(sources);
	let saved = $derived(sources);
	let dragging = $state<string | null>(null);
	/** Moves count from where the row was taken, so the rows it only passes stay as they were. */
	let taken: { rows: StreamSource[]; from: number } | null = null;
	let keepFocus = false;
	let moved = $state('');
	let list = $state<HTMLElement>();

	async function store(body: StreamSourceRow[]) {
		try {
			rows = saved = await saveStreamSources(body);
		} catch (e) {
			rows = saved;
			toasts.error("Couldn't save the stream sources", e);
		}
	}

	function change(at: number, to: Partial<StreamSourceRow>) {
		rows = rows.map((r, i) => (i === at ? { ...r, ...to } : r));
		void store(toSave(rows));
	}

	const at = (source: string) => rows.findIndex((r) => r.source === source);

	function drag(e: PointerEvent) {
		if (!dragging || !taken || !list) return;
		const from = at(dragging);
		const over = [...list.children].findIndex((li) => {
			const box = li.getBoundingClientRect();
			return e.clientY >= box.top && e.clientY < box.bottom;
		});
		if (over < 0 || over === from) return;
		const box = list.children[over].getBoundingClientRect();
		const middle = box.top + box.height / 2;
		if (over > from ? e.clientY > middle : e.clientY < middle)
			rows = moveRow(taken.rows, taken.from, over);
	}

	function drop() {
		if (!dragging) return;
		dragging = taken = null;
		if (rows !== saved) void store(toSave(rows));
	}

	function cancel() {
		dragging = taken = null;
		rows = saved;
	}

	async function onkeydown(e: KeyboardEvent, source: string) {
		const step = { ArrowUp: -1, ArrowDown: 1 }[e.key];
		if (!step) return;
		e.preventDefault();
		const handle = e.currentTarget as HTMLElement;
		const from = at(source);
		if (!rows[from + step]) return;
		taken ??= { rows, from };
		rows = moveRow(taken.rows, taken.from, from + step);
		moved = `${rows[from + step].name}: ${from + step + 1} of ${rows.length}`;
		// Moving the row takes the focus off its handle, which is not the end of the move.
		keepFocus = true;
		await store(toSave(rows));
		handle.focus();
		keepFocus = false;
	}
</script>

<SectionCard
	id="stream-sources"
	title="Stream sources"
	help="Where kobload looks when you press play, from the top down. The order decides who is asked. The best release is still listed first, wherever it came from."
>
	<ol bind:this={list}>
		{#each rows as row, i (row.source)}
			{const off = $derived(!row.on || !row.available)}
			<li
				class={{ off, held: dragging === row.source, joined: i > 0 && row.when === 'with_above' }}
			>
				<button
					type="button"
					class="grip"
					aria-label="Move {row.name}"
					title="Drag, or use the up and down keys"
					onpointerdown={(e) => {
						e.currentTarget.setPointerCapture(e.pointerId);
						dragging = row.source;
						taken = { rows, from: i };
					}}
					onpointermove={drag}
					onpointerup={drop}
					onpointercancel={cancel}
					onkeydown={(e) => onkeydown(e, row.source)}
					onblur={() => {
						if (!keepFocus) taken = null;
					}}
				>
					<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
						{#each [6, 12, 18] as y (y)}
							<circle cx="9" cy={y} r="1.6" /><circle cx="15" cy={y} r="1.6" />
						{/each}
					</svg>
				</button>
				<div class="text">
					<span class="name">{row.name}</span>
					<span class="sub">{sourceHelp(row)}</span>
				</div>
				<select
					class="select"
					aria-label="When to ask {row.name}"
					disabled={off}
					value={row.when}
					onchange={(e) => change(i, { when: e.currentTarget.value as When })}
				>
					{#each choices(i) as c (c.value)}<option value={c.value}>{c.label}</option>{/each}
				</select>
				<Switch
					checked={row.on && row.available}
					disabled={!row.available}
					label="Ask {row.name}"
					onchange={(on) => change(i, { on })}
				/>
			</li>
		{/each}
	</ol>
	<p class="foot">
		“If nothing found yet” asks only when the sources above it had nothing to play.
		<button type="button" class="btn btn-ghost btn-sm" onclick={() => store([])}>
			Back to the default
		</button>
	</p>
	<p class="sr-only" role="status">{moved}</p>
</SectionCard>

<style>
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 60px;
		padding: 8px 0;
		border-top: 1px solid var(--line-soft);
	}
	li:first-child,
	li.joined {
		border-top-color: transparent;
	}
	li.held {
		background: var(--elev2);
		border-radius: var(--r2);
	}
	.grip {
		flex: none;
		display: grid;
		place-items: center;
		width: 32px;
		height: var(--hit);
		color: var(--text-lo);
		cursor: grab;
		touch-action: none;
	}
	.held .grip {
		cursor: grabbing;
	}
	.grip circle {
		fill: currentColor;
	}
	.text {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.name {
		font-weight: 600;
		color: var(--text-hi);
		overflow-wrap: anywhere;
	}
	.off .name {
		color: var(--text-lo);
	}
	.sub,
	.foot {
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
	.select {
		flex: none;
		width: 190px;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 8px;
		margin: 12px 0 0;
	}
	@media (max-width: 720px) {
		li {
			flex-wrap: wrap;
		}
		.text {
			flex-basis: calc(100% - 120px);
		}
		.select {
			order: 1;
			width: calc(100% - 44px);
			margin-left: 44px;
		}
	}
</style>
