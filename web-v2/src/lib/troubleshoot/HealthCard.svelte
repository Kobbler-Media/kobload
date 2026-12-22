<script lang="ts">
	import { formatAge, IconTile, toasts } from '@koblibs/ui';
	import Check from '@lucide/svelte/icons/check';
	import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
	import CircleAlert from '@lucide/svelte/icons/circle-alert';
	import { runFix } from '#lib/api/health.js';
	import { toTone } from '#lib/ui/tone.js';
	import type { HealthResult } from './loadHealth.js';
	import Panel from './Panel.svelte';

	let { result, onchanged }: { result: HealthResult; onchanged: () => Promise<void> } = $props();

	let fixing = $state<string | null>(null);

	async function fix(action: string, label: string) {
		fixing = action;
		try {
			const said = (await runFix(action))?.message;
			toasts.show(said ?? `Done: ${label.toLowerCase()}.`);
			await onchanged();
		} catch (e) {
			toasts.error("That didn't work", e);
		} finally {
			fixing = null;
		}
	}
</script>

<Panel
	title="Health check"
	id="health-title"
	aside={result.health ? `Checked ${formatAge(result.health.checked_at)}` : undefined}
>
	{#if result.error}
		<p class="err">{result.error}</p>
	{:else if result.health}
		<ul>
			{#each result.health.checks as c, i (i)}
				{const tone = $derived(toTone(c.tone))}
				<li>
					<IconTile
						{tone}
						size="sm"
						label={tone === 'ok' ? 'Fine' : tone === 'bad' ? 'Problem' : 'Worth a look'}
					>
						{#if tone === 'ok'}<Check />{:else if tone === 'bad'}<CircleAlert
							/>{:else}<TriangleAlert />{/if}
					</IconTile>
					<div class="text">
						<strong>{c.title}</strong>
						{#if c.body}<p>{c.body}</p>{/if}
					</div>
					{#if c.fix}
						{const f = $derived(c.fix)}
						<button
							class="btn btn-ghost btn-sm"
							disabled={fixing !== null}
							onclick={() => fix(f.action, f.label)}
						>
							{fixing === f.action ? 'Working…' : f.label}
						</button>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</Panel>

<style>
	ul {
		list-style: none;
		padding: 0;
		display: grid;
	}
	li {
		display: grid;
		grid-template-columns: auto 1fr auto;
		gap: 14px;
		align-items: start;
		padding: 14px 0;
		border-top: 1px solid var(--line-soft);
	}
	li:first-child {
		border-top: 0;
		padding-top: 4px;
	}
	.text {
		min-width: 0;
	}
	strong {
		display: block;
		font-weight: 650;
	}
	p {
		color: var(--text-md);
		font-size: var(--fs-sm);
		margin-top: 2px;
		overflow-wrap: anywhere;
	}
	.err {
		color: var(--err);
	}
	@media (max-width: 600px) {
		li {
			grid-template-columns: auto 1fr;
		}
		li > button {
			grid-column: 2;
			justify-self: start;
		}
	}
</style>
