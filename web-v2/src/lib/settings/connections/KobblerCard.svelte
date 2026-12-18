<script lang="ts">
	import Link from '@lucide/svelte/icons/link';
	import { IconTile, StatusPill, formatAge } from '@koblibs/ui';
	import type { ApiKey } from '#lib/api/keys.js';
	import type { SettingsSummary } from '#lib/api/types.js';
	import { pill } from '#lib/ui/tone.js';
	import { kobblerKey } from './connections.js';

	type Row = SettingsSummary['sections'][number]['rows'][number];

	let { row, nats, keys }: { row?: Row; nats?: { connected: boolean }; keys: ApiKey[] } = $props();

	const key = $derived(kobblerKey(keys));
	const sub = $derived(row?.sub ?? (key ? `Uses the "${key.name}" key` : 'Not linked yet'));
</script>

<section class="card" id="section-kobbler" aria-labelledby="h-kobbler">
	<header>
		<IconTile accent="down" label="Kobbler"><Link /></IconTile>
		<div class="t">
			<h2 id="h-kobbler">{row?.title ?? 'Kobbler'}</h2>
			<p class="help">{sub}</p>
		</div>
		{#if row?.pill}<StatusPill {...pill(row.pill)} />{/if}
	</header>
	<dl>
		<div>
			<dt>Calls kobload</dt>
			<dd>
				{#if key}{key.last_used_at
						? `last ${formatAge(key.last_used_at)}, with the "${key.name}" key`
						: `"${key.name}" key not used yet`}
				{:else}No key named Kobbler. Make one under API keys and paste it into Kobbler's settings.{/if}
			</dd>
		</div>
		{#if nats}
			<div>
				<dt>Messages (NATS)</dt>
				<dd>{nats.connected ? 'Connected' : 'Not connected'}</dd>
			</div>
		{/if}
	</dl>
</section>

<style>
	.card {
		padding: 20px clamp(16px, 2vw, 24px);
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		scroll-margin-top: calc(var(--topbar-h) + 16px);
	}
	header {
		display: flex;
		align-items: center;
		gap: 12px;
		margin-bottom: 12px;
	}
	.t {
		flex: 1;
		min-width: 0;
	}
	h2 {
		font-size: var(--fs-lg);
	}
	.help {
		color: var(--text-lo);
		font-size: var(--fs-sm);
		margin-top: 2px;
	}
	dl {
		margin: 0;
	}
	dl > div {
		display: flex;
		justify-content: space-between;
		gap: 16px;
		padding: 8px 0;
		border-top: 1px solid var(--line-soft);
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		margin: 0;
		text-align: right;
		color: var(--text-hi);
	}
	@media (max-width: 520px) {
		dl > div {
			flex-direction: column;
			gap: 2px;
		}
		dd {
			text-align: left;
		}
	}
</style>
