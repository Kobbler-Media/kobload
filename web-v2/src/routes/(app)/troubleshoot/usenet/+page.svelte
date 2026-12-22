<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import {
		AreaChart,
		EmptyState,
		IconTile,
		Segmented,
		StatTile,
		StatusPill,
		toasts
	} from '@koblibs/ui';
	import Download from '@lucide/svelte/icons/download';
	import Play from '@lucide/svelte/icons/play';
	import { listDownloads } from '#lib/api/downloads.js';
	import { usenetStatus, usenetTraffic } from '#lib/api/usenet.js';
	import type { SpeedRange, UsenetStatus, UsenetTraffic } from '#lib/api/types.js';
	import { speedLabels } from '#lib/home/home.js';
	import { link, route } from '#lib/shell/link.js';
	import { formatRate, hasSeries } from '#lib/shell/speed.js';
	import {
		accounts,
		activitySentence,
		engineOf,
		jobLine,
		runningLine,
		sinceStart,
		streamLine,
		usageLine
	} from '#lib/troubleshoot/engine.js';
	import Panel from '#lib/troubleshoot/Panel.svelte';
	import ToolHead from '#lib/troubleshoot/ToolHead.svelte';
	import PauseMenu from '#lib/downloads/PauseMenu.svelte';

	let { data } = $props();

	const POLL_MS = 2_500;
	// The history is kept per minute; every 30 s is plenty.
	const TRAFFIC_EVERY = 12;
	const RANGES = [
		{ value: 'today', label: 'Today' },
		{ value: '7d', label: '7 days' },
		{ value: '30d', label: '30 days' }
	];

	let status = $state<UsenetStatus>(untrack(() => data.status));
	let traffic = $state<UsenetTraffic>(untrack(() => data.traffic));
	let names = $state(new Map<string, { id: string; title: string }>());
	let unreachable = $state(false);

	const engine = $derived(engineOf(status));
	const rows = $derived(engine ? accounts(engine, data.servers) : []);
	const busy = $derived(engine?.providers.reduce((n, p) => n + p.in_use, 0) ?? 0);
	const max = $derived(engine?.providers.reduce((n, p) => n + p.max, 0) ?? 0);
	const rate = $derived(formatRate(engine?.speed_bps ?? 0).split(' '));
	const streamed = $derived(hasSeries(traffic.streams));
	const totals = $derived(traffic.engine ? sinceStart(traffic.engine) : []);
	const startedOn = $derived(
		traffic.engine
			? new Date(traffic.engine.started_at).toLocaleString('en-GB', {
					day: 'numeric',
					month: 'short',
					hour: '2-digit',
					minute: '2-digit'
				})
			: ''
	);

	async function pick(range: string) {
		try {
			traffic = await usenetTraffic(range as SpeedRange);
		} catch (e) {
			toasts.error("Couldn't load that range", e);
		}
	}

	async function loadNames() {
		try {
			const page = await listDownloads({ limit: 100 });
			names = new Map(
				page.items.flatMap((d) => {
					const ext = (d as { external_id?: string | null }).external_id;
					return ext ? [[ext, { id: d.id, title: d.title ?? d.name }] as const] : [];
				})
			);
		} catch {
			// Rows fall back to "A download"; the engine view itself still works.
		}
	}

	onMount(() => {
		let timer: ReturnType<typeof setTimeout> | undefined;
		let ctrl: AbortController | undefined;
		let ticks = 0;
		const tick = async () => {
			ctrl = new AbortController();
			try {
				status = await usenetStatus(ctrl.signal);
				unreachable = false;
				const e = engineOf(status);
				if (++ticks % TRAFFIC_EVERY === 0) traffic = await usenetTraffic(traffic.range);
				if (e?.jobs.some((j) => !names.has(j.id))) void loadNames();
			} catch (err) {
				if (!(err instanceof DOMException)) unreachable = true;
			}
			if (!ctrl.signal.aborted) timer = setTimeout(tick, POLL_MS);
		};
		const sync = () => {
			clearTimeout(timer);
			ctrl?.abort();
			if (document.visibilityState === 'visible') void tick();
		};
		void loadNames();
		document.addEventListener('visibilitychange', sync);
		sync();
		return () => {
			document.removeEventListener('visibilitychange', sync);
			clearTimeout(timer);
			ctrl?.abort();
		};
	});
</script>

<div class="page">
	<ToolHead
		back={link('/troubleshoot')}
		title="Usenet engine"
		sub="kobload's own usenet downloader and streamer. Live."
	>
		{#snippet actions()}
			{#if engine}<PauseMenu />{/if}
		{/snippet}
	</ToolHead>

	{#if status.engine === 'not_configured'}
		<EmptyState
			title="The usenet engine isn't set up"
			detail="Add a usenet account under How we download and kobload downloads and streams usenet itself."
		>
			<a class="btn btn-primary" href={route('/settings/[section]', { section: 'downloaders' })}>
				Set it up
			</a>
		</EmptyState>
	{:else if !engine}
		<EmptyState
			title="The engine isn't answering"
			detail="kobload can't reach its usenet engine right now. This page keeps trying."
		/>
	{:else}
		{#if unreachable}<p class="warn" role="status">
				Lost touch with the server. Showing the last reading.
			</p>{/if}
		<div class="tiles">
			<StatTile value={rate[0]} unit={rate[1]} label="right now" />
			<StatTile value="{busy} of {max}" label="connections busy" />
			<StatTile
				value={String(engine.jobs.length + engine.streams.length)}
				label="running: {runningLine(engine)}"
			/>
			<StatTile
				value={engine.activity.kind === 'idle'
					? 'Idle'
					: engine.activity.kind === 'provider_failing' ||
						  engine.activity.kind === 'paused_low_disk'
						? 'Stuck'
						: 'Busy'}
				label={activitySentence(engine.activity)}
			/>
		</div>

		{#if totals.length}
			<div class="tiles">
				{#each totals as t (t.label)}<StatTile
						value={t.value}
						unit={t.unit}
						label={t.label}
					/>{/each}
				<StatTile value={startedOn} label="when the engine last started" />
			</div>
		{/if}

		<Panel title="Speed">
			{#snippet actions()}
				<Segmented label="Range" options={RANGES} value={traffic.range} onchange={pick} />
			{/snippet}
			{#if hasSeries(traffic.downloads) || streamed}
				<AreaChart
					values={traffic.downloads.curve}
					name="Downloads"
					series={[{ values: traffic.streams.curve, name: 'Streams', color: 'var(--acc-live)' }]}
					label="Usenet engine download and stream speed"
					height={120}
					labels={speedLabels(traffic.range, new Date())}
				/>
				<p class="muted sums">
					Downloads {formatRate(traffic.downloads.avg_bps)} on average, {formatRate(
						traffic.downloads.peak_bps
					)} at best. Streams {formatRate(traffic.streams.avg_bps)} on average, {formatRate(
						traffic.streams.peak_bps
					)} at best.
				</p>
			{:else}
				<p class="muted">Nothing moved through the engine in this range.</p>
			{/if}
		</Panel>

		<Panel title="Accounts" aside="In order of use">
			{#if rows.length}
				<ul class="accounts">
					{#each rows as a (a.key)}
						{const usage = $derived(usageLine(traffic, a.key))}
						<li>
							<div class="who">
								<strong>{a.name}</strong><span>{a.sub}</span>{#if usage}<span>{usage}</span>{/if}
							</div>
							<div class="conn">
								<div class="lbl"><span>Connections</span><span>{a.busy} busy of {a.max}</span></div>
								<div
									class="bar"
									role="meter"
									aria-label="{a.name} connections"
									aria-valuemin={0}
									aria-valuemax={a.max}
									aria-valuenow={a.busy}
								>
									<span style:width="{a.max ? (a.busy / a.max) * 100 : 0}%"></span>
								</div>
							</div>
							<div class="share">
								{#if a.share !== undefined}<strong>
										{(a.share * 100).toFixed(a.share < 0.1 ? 1 : 0)}%
									</strong> of what's running now{:else}<span class="muted">
										nothing running
									</span>{/if}
							</div>
							<StatusPill
								label={a.failing ? 'Not answering' : 'Answering'}
								tone={a.failing ? 'bad' : 'ok'}
							/>
						</li>
					{/each}
				</ul>
			{:else}
				<p class="muted">No accounts are connected.</p>
			{/if}
		</Panel>

		<Panel title="Working on">
			{#if engine.jobs.length || engine.streams.length}
				<ul class="work">
					{#each engine.jobs as j (j.id)}
						{const n = $derived(names.get(j.id))}
						<li>
							<IconTile tone="busy" size="sm"><Download /></IconTile>
							<div>
								{#if n}<a href={route('/downloads/[id]', { id: n.id })}>{n.title}</a>{:else}<strong>
										A download
									</strong>{/if}
								<span>{jobLine(j, formatRate)}</span>
							</div>
						</li>
					{/each}
					{#each engine.streams as s (s.id)}
						<li>
							<IconTile tone="busy" size="sm"><Play /></IconTile>
							<div><strong>{s.name}</strong><span>{streamLine(s, formatRate)}</span></div>
						</li>
					{/each}
				</ul>
			{:else}
				<p class="muted">Nothing right now.</p>
			{/if}
		</Panel>
	{/if}
</div>

<style>
	.page > :global(.panel) {
		margin-bottom: 24px;
	}
	.tiles {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 1fr));
		gap: 16px;
		margin-bottom: 24px;
	}
	.warn {
		color: var(--warn);
		margin-bottom: 12px;
	}
	.sums {
		margin-top: 12px;
		font-size: var(--fs-sm);
	}
	ul {
		list-style: none;
		padding: 0;
	}
	.accounts li {
		display: grid;
		grid-template-columns: minmax(0, 1.2fr) minmax(0, 1.6fr) minmax(0, 1fr) auto;
		gap: 20px;
		align-items: center;
		padding: 14px 0;
		border-top: 1px solid var(--line-soft);
	}
	.accounts li:first-child {
		border-top: 0;
	}
	.who,
	.work div {
		display: grid;
		min-width: 0;
	}
	.who strong,
	.work strong,
	.work a {
		font-weight: 650;
		color: var(--text-hi);
	}
	.who span,
	.work span,
	.lbl {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.lbl {
		display: flex;
		justify-content: space-between;
		margin-bottom: 6px;
	}
	.bar {
		height: 6px;
		border-radius: var(--pill);
		background: var(--progress-track);
		overflow: hidden;
	}
	.bar span {
		display: block;
		height: 100%;
		background: var(--acc-down);
	}
	.share {
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.work li {
		display: flex;
		align-items: center;
		gap: 14px;
		padding: 10px 0;
		border-top: 1px solid var(--line-soft);
	}
	.work li:first-child {
		border-top: 0;
	}
	@media (max-width: 900px) {
		.accounts li {
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 10px 16px;
		}
		.conn,
		.share {
			grid-column: 1 / -1;
		}
		.accounts li > :global(.pill) {
			grid-row: 1;
			grid-column: 2;
		}
	}
</style>
