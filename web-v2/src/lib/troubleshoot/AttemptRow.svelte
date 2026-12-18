<script lang="ts">
	import { StatusPill, StoryStep, StoryTimeline } from '@koblibs/ui';
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import { attemptEvents, type AttemptEvent, type StreamAttempt } from '#lib/api/streamlog.js';
	import { formatRate } from '#lib/shell/speed.js';
	import { attemptPill, attemptTitle, elapsed } from './streamlog.js';
	import { clock, when } from './time.js';

	let { attempt: a }: { attempt: StreamAttempt } = $props();

	let open = $state(false);
	let events = $state<AttemptEvent[] | null>(null);
	let failed = $state(false);

	async function loadEvents() {
		try {
			events = await attemptEvents(a.id);
			failed = false;
		} catch {
			failed = true;
		}
	}

	// An open attempt's timeline follows its live updates.
	$effect(() => {
		void a.updated_at;
		if (open) void loadEvents();
	});

	const pill = $derived(attemptPill(a.status));
	const pct = $derived(Math.round((a.progress ?? 0) * 100));
</script>

<div class="att">
	<button class="row" aria-expanded={open} onclick={() => (open = !open)}>
		<span class="main">
			<strong>{attemptTitle(a)}</strong>
			<span class="meta">
				{[
					a.origin === 'play' ? 'Playback' : 'Warm probe',
					a.provider_name,
					a.cached === null ? null : a.cached ? 'Already cached' : 'Not cached',
					a.ready_at ? `ready in ${elapsed(a.created_at, a.ready_at)}` : null,
					when(a.created_at)
				]
					.filter(Boolean)
					.join(' · ')}
			</span>
			{#if a.status === 'caching' && a.progress !== null}
				<span class="prog">
					<span class="bar"><span style:width="{pct}%"></span></span>{pct}%{a.speed
						? ` · ${formatRate(a.speed)}`
						: ''}
				</span>
			{/if}
			{#if a.error}<span class="err">{a.error}</span>{/if}
		</span>
		<StatusPill {...pill} />
		<ChevronDown size={18} aria-hidden="true" />
	</button>
	{#if open}
		<div class="detail">
			<dl>
				<dt>Release key</dt>
				<dd>{a.release_key}</dd>
				{#if a.file_name || a.file_id !== null}<dt>File</dt>
					<dd>{a.file_name ?? `#${a.file_id}`}</dd>{/if}
				{#if a.torrent_id}<dt>{a.provider_name} id</dt>
					<dd>{a.torrent_id}</dd>{/if}
				{#if a.ready_at}<dt>Ready at</dt>
					<dd>{when(a.ready_at)}</dd>{/if}
				<dt>Last update</dt>
				<dd>{when(a.updated_at)}</dd>
			</dl>
			{#if failed}
				<p class="err">Couldn't load what happened.</p>
			{:else if events === null}
				<p class="muted">Loading…</p>
			{:else if events.length}
				<StoryTimeline label="What happened">
					{#each events as e (e.id)}
						<StoryStep
							title={e.event_type.replace(/_/g, ' ')}
							time={clock(e.created_at)}
							tone={/fail|error|refus/.test(e.event_type) ? 'bad' : 'quiet'}
						>
							<p class="msg">{e.message}</p>
						</StoryStep>
					{/each}
				</StoryTimeline>
			{:else}
				<p class="muted">Nothing logged for this attempt.</p>
			{/if}
		</div>
	{/if}
</div>

<style>
	.att {
		border-top: 1px solid var(--line-soft);
	}
	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto 18px;
		gap: 12px;
		align-items: center;
		width: 100%;
		text-align: left;
		padding: 10px 0;
		min-height: var(--hit);
	}
	.row :global(svg) {
		color: var(--text-lo);
		transition: transform 0.15s;
	}
	.row[aria-expanded='true'] > :global(svg) {
		transform: rotate(180deg);
	}
	.main {
		display: grid;
		gap: 2px;
		min-width: 0;
	}
	strong {
		font-weight: 600;
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.meta {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.prog {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: var(--fs-xs);
		color: var(--acc-down);
	}
	.bar {
		flex: 0 1 160px;
		height: 4px;
		border-radius: var(--pill);
		background: var(--progress-track);
		overflow: hidden;
	}
	.bar span {
		display: block;
		height: 100%;
		background: var(--acc-down);
	}
	.err {
		font-size: var(--fs-xs);
		color: var(--err);
		overflow-wrap: anywhere;
	}
	.detail {
		padding: 0 0 12px;
		display: grid;
		gap: 12px;
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 4px 12px;
		font-size: var(--fs-xs);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		overflow-wrap: anywhere;
	}
	.msg {
		font-size: var(--fs-sm);
		color: var(--text-md);
		overflow-wrap: anywhere;
	}
</style>
