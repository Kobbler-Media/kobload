<script lang="ts">
	import { formatBytes, ScoreBar, StatusPill } from '@koblibs/ui';
	import type { StreamAttempt, StreamOption, StreamSearch } from '#lib/api/streamlog.js';
	import { route } from '#lib/shell/link.js';
	import { formatRate } from '#lib/shell/speed.js';
	import { toggled } from '#lib/ui/sets.js';
	import AttemptRow from './AttemptRow.svelte';
	import { attemptPill, availability, optionOf, optionScore } from './streamlog.js';
	import { when } from './time.js';

	let { search, attempts }: { search: StreamSearch; attempts: StreamAttempt[] } = $props();

	const COLLAPSED = 8;
	let showAll = $state(false);
	let opened = $state<Set<number>>(new Set());

	const owner = $derived(new Map(attempts.map((a) => [a.id, optionOf(search.options, a)])));
	const attemptsFor = (o: StreamOption) => attempts.filter((a) => owner.get(a.id) === o);
	const unlisted = $derived(attempts.filter((a) => !owner.get(a.id)));
	const playing = $derived(attempts.find((a) => a.origin === 'play'));
	const playingOption = $derived(playing ? owner.get(playing.id) : undefined);
	const visible = $derived(showAll ? search.options : search.options.slice(0, COLLAPSED));

	function toggle(rank: number) {
		opened = toggled(opened, rank);
	}
</script>

<article class="card">
	<header>
		<div>
			<h2>{search.title}</h2>
			<p class="meta">
				{when(search.created_at)} · {search.options.length} option{search.options.length === 1
					? ''
					: 's'} · {attempts.length} tried
			</p>
		</div>
		<a class="btn btn-quiet btn-sm" href={route('/troubleshoot/searches/[id]', { id: search.id })}>
			Why this one?
		</a>
	</header>

	{#if playing}
		{const p = $derived(attemptPill(playing.status))}
		<div class="playing">
			<div class="ph">
				<span class="label">Playing</span>
				{#if playingOption}<span class="rank">#{playingOption.rank}</span>{/if}
				<strong>{playing.release_title ?? playing.release_key}</strong>
				<StatusPill {...p} />
			</div>
			{#if playing.status === 'caching'}
				{const pct = $derived(Math.round((playing.progress ?? 0) * 100))}
				<p class="prog">
					<span class="bar"><span style:width="{pct}%"></span></span>{pct}%
					{#if playing.speed}· {formatRate(playing.speed)}{/if}
					{#if playing.speed && playingOption?.size && playing.progress !== null}
						· about {Math.max(
							1,
							Math.round(((1 - playing.progress) * playingOption.size) / playing.speed / 60)
						)} min left
					{/if}
				</p>
			{/if}
			{#if playing.error}<p class="err">{playing.error}</p>{/if}
			{#if playingOption?.why.length}
				<ul class="chips" aria-label="Why it ranked here">
					{#each playingOption.why as w (w)}<li>{w}</li>{/each}
				</ul>
			{/if}
		</div>
	{/if}

	<ol class="options">
		{#each visible as o (o.rank)}
			{const tried = $derived(attemptsFor(o))}
			{const av = $derived(availability(o.availability))}
			<li class={{ mine: o === playingOption }}>
				<button
					class="opt"
					aria-expanded={opened.has(o.rank)}
					disabled={!tried.length}
					onclick={() => toggle(o.rank)}
				>
					<span class="rank">#{o.rank}</span>
					<span class="main">
						<strong>{o.release_title}</strong>
						<span class="meta">
							{[formatBytes(o.size), o.source_type, o.indexer, av?.label]
								.filter(Boolean)
								.join(' · ')}
						</span>
						{#if o.why.length}
							<span class="chips">
								{#each o.why as w (w)}<span>{w}</span>{/each}
							</span>
						{/if}
					</span>
					<span class="score">
						<ScoreBar value={optionScore(o.total_score)} label="Score of #{o.rank}" />
					</span>
					<span class="tried">
						{#each tried as a (a.id)}
							{const p = $derived(attemptPill(a.status))}
							<StatusPill
								label="{a.origin === 'play' ? 'Played: ' : ''}{p.label}{a.status === 'caching'
									? ` ${Math.round((a.progress ?? 0) * 100)}%`
									: ''}"
								tone={p.tone}
							/>
						{:else}
							<span class="untried">not tried</span>
						{/each}
					</span>
				</button>
				{#if opened.has(o.rank)}
					<div class="attempts">
						{#each tried as a (a.id)}<AttemptRow attempt={a} />{/each}
					</div>
				{/if}
			</li>
		{/each}
	</ol>
	{#if search.options.length > COLLAPSED}
		<button class="btn btn-quiet btn-sm more" onclick={() => (showAll = !showAll)}>
			{showAll ? 'Show fewer' : `Show all ${search.options.length} options`}
		</button>
	{/if}

	{#if unlisted.length}
		<h3>Other releases tried</h3>
		{#each unlisted as a (a.id)}<AttemptRow attempt={a} />{/each}
	{/if}
</article>

<style>
	.card {
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		border-radius: var(--r3);
		padding: 18px 20px;
		display: grid;
		gap: 12px;
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 12px;
		flex-wrap: wrap;
	}
	h2 {
		font-size: var(--fs-md);
		font-weight: 700;
	}
	h3 {
		font-size: var(--fs-sm);
		font-weight: 650;
		margin-top: 4px;
	}
	.meta {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.playing {
		border: 1px solid color-mix(in srgb, var(--acc-down) 50%, transparent);
		border-radius: var(--r2);
		padding: 12px 14px;
		display: grid;
		gap: 6px;
	}
	.ph {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
		min-width: 0;
	}
	.ph strong {
		flex: 1 1 200px;
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 600;
	}
	.label {
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--acc-down);
	}
	.rank {
		color: var(--text-lo);
		font-variant-numeric: tabular-nums;
		font-size: var(--fs-sm);
	}
	.prog {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 6px;
		font-size: var(--fs-xs);
		color: var(--acc-down);
	}
	.bar {
		flex: 0 1 200px;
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
		color: var(--err);
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		list-style: none;
		padding: 0;
	}
	.chips > :global(*) {
		font-size: var(--fs-xs);
		padding: 2px 8px;
		border-radius: var(--pill);
		background: var(--elev3);
		color: var(--text-md);
	}
	.options {
		list-style: none;
		padding: 0;
	}
	.options > li {
		border-top: 1px solid var(--line-soft);
	}
	.options > li.mine {
		background: color-mix(in srgb, var(--acc-down) 6%, transparent);
	}
	.opt {
		display: grid;
		grid-template-columns: 36px minmax(0, 1fr) 140px minmax(0, auto);
		gap: 12px;
		align-items: center;
		width: 100%;
		text-align: left;
		padding: 10px 4px;
		min-height: var(--hit);
	}
	.opt:disabled {
		cursor: default;
		opacity: 1;
	}
	.main {
		display: grid;
		gap: 3px;
		min-width: 0;
	}
	.main strong {
		font-weight: 600;
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.tried {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		justify-content: flex-end;
	}
	.untried {
		font-size: var(--fs-xs);
		color: var(--text-xlo);
	}
	.attempts {
		padding: 0 4px 0 52px;
	}
	.more {
		justify-self: start;
		color: var(--action);
	}
	@media (max-width: 720px) {
		.card {
			padding: 14px;
		}
		.opt {
			grid-template-columns: 28px minmax(0, 1fr);
		}
		.score,
		.tried {
			grid-column: 2;
			justify-content: flex-start;
		}
		.attempts {
			padding-left: 0;
		}
	}
</style>
