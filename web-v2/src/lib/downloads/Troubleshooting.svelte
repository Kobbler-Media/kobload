<script lang="ts">
	import ChevronDown from '@lucide/svelte/icons/chevron-down';
	import { goto } from '$app/navigation';
	import { toasts } from '@koblibs/ui';
	import { getWantDetail } from '#lib/api/wanted.js';
	import { route } from '#lib/shell/link.js';
	import type { DownloadDetail, DownloadEvent } from '#lib/api/types.js';
	import { idFacts, kobblerFacts } from './detail.js';

	let { download: d, events }: { download: DownloadDetail; events: DownloadEvent[] } = $props();

	const json = (v: unknown) => JSON.stringify(v, null, 2);
	const kobbler = $derived(kobblerFacts(d));
	const ids = $derived(idFacts(d));
	const sourceName = $derived(
		typeof d.release_payload?.indexer === 'string' ? d.release_payload.indexer : (d.source ?? '')
	);
	async function openWant() {
		if (!d.watch_pattern_source_system || !d.watch_pattern_source_id) return;
		try {
			const w = await getWantDetail({
				source_system: d.watch_pattern_source_system,
				source_id: d.watch_pattern_source_id
			});
			await goto(route('/wanted/[id]', { id: w.pattern.id }));
		} catch (e) {
			toasts.error("Couldn't open the want", e);
		}
	}
	const metadata = $derived(d.metadata && Object.keys(d.metadata).length ? d.metadata : null);
</script>

<section class="card" aria-labelledby="ts-h">
	<h2 id="ts-h">For troubleshooting</h2>

	<details>
		<summary>
			<span>Every event, as logged</span><span class="aside">
				{events.length} event{events.length === 1 ? '' : 's'}
			</span><ChevronDown size={16} />
		</summary>
		{#if events.length}
			<ol class="events">
				{#each events as e (e.id)}
					<li>
						<div class="ev-head">
							<code>{e.event_type}</code><time>{new Date(e.created_at).toLocaleString()}</time>
						</div>
						{#if e.message}<p>{e.message}</p>{/if}
						{#if e.details}<pre>{json(e.details)}</pre>{/if}
					</li>
				{/each}
			</ol>
		{:else}
			<p class="none">Nothing logged.</p>
		{/if}
	</details>

	<details>
		<summary>
			<span>What the downloader reported</span><span class="aside">
				{d.download_client_name ?? d.protocol}
			</span><ChevronDown size={16} />
		</summary>
		{#if d.client_progress}<pre>{json(d.client_progress)}</pre>{:else}<p class="none">
				The download app hasn't reported anything.
			</p>{/if}
	</details>

	<details>
		<summary>
			<span>What the source sent</span><span class="aside">{sourceName}</span><ChevronDown
				size={16}
			/>
		</summary>
		{#if d.release_payload}<pre>{json(d.release_payload)}</pre>{:else}<p class="none">
				No release details were kept.
			</p>{/if}
	</details>

	<details>
		<summary>
			<span>What Kobbler was told</span><span class="aside">
				{d.callback_attempts ? `${d.callback_attempts} tries` : ''}
			</span><ChevronDown size={16} />
		</summary>
		<dl>
			{#each kobbler as [k, v] (k)}<dt>{k}</dt>
				<dd>{v}</dd>{/each}
		</dl>
		{#if metadata}
			<p class="sub">Sent back with it</p>
			<pre>{json(metadata)}</pre>
		{/if}
	</details>

	<details>
		<summary>
			<span>IDs</span><span class="aside">for bug reports</span><ChevronDown size={16} />
		</summary>
		<dl>
			{#each ids as [k, v] (k)}<dt>{k}</dt>
				<dd><code>{v}</code></dd>{/each}
		</dl>
		{#if d.watch_pattern_source_id}
			<button type="button" class="btn btn-quiet btn-sm want" onclick={openWant}>
				Open the want it came from
			</button>
		{/if}
	</details>
</section>

<style>
	.card {
		padding: 20px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		min-width: 0;
	}
	h2 {
		margin: 0 0 8px;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	details {
		border-top: 1px solid var(--line-soft);
	}
	summary {
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: var(--hit);
		cursor: pointer;
		list-style: none;
		font-weight: 600;
		font-size: var(--fs-sm);
	}
	summary::-webkit-details-marker {
		display: none;
	}
	summary span:first-child {
		flex: 1;
	}
	.aside {
		font-weight: 400;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	details[open] summary :global(svg) {
		transform: rotate(180deg);
	}
	pre {
		margin: 0 0 12px;
		padding: 12px;
		max-height: 360px;
		overflow: auto;
		border-radius: var(--r2);
		background: var(--bg);
		font-size: var(--fs-xs);
		white-space: pre-wrap;
		word-break: break-all;
	}
	.events {
		margin: 0 0 12px;
		padding: 0;
		list-style: none;
		display: grid;
		gap: 12px;
	}
	.ev-head {
		display: flex;
		justify-content: space-between;
		gap: 8px;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.events p {
		margin: 2px 0 4px;
		font-size: var(--fs-sm);
	}
	dl {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 6px 12px;
		margin: 0 0 12px;
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		margin: 0;
		word-break: break-all;
	}
	.want {
		margin-bottom: 12px;
	}
	.none,
	.sub {
		margin: 0 0 12px;
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
</style>
