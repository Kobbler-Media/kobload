<script lang="ts">
	import { Switch, toasts } from '@koblibs/ui';
	import { setLogSettings, type LogSettings } from '#lib/api/logs.js';
	import { RETENTION } from './retention.js';
	import Panel from './Panel.svelte';

	let { settings, only }: { settings: LogSettings; only?: keyof LogSettings } = $props();

	let current = $derived<LogSettings>({ ...settings });

	const ROWS: { key: keyof LogSettings; label: string; help: string }[] = [
		{
			key: 'search_logging_enabled',
			label: 'Searches',
			help: 'Every release a search looked at, and its score'
		},
		{
			key: 'feed_logging_enabled',
			label: 'New releases from sites',
			help: 'What each site sent and why we skipped it'
		},
		{
			key: 'debrid_logging_enabled',
			label: 'Streaming',
			help: 'Each stream Kobbler started and what was tried'
		}
	];

	async function set(key: keyof LogSettings, on: boolean) {
		const before = current[key];
		current = { ...current, [key]: on };
		try {
			await setLogSettings({ [key]: on });
		} catch (e) {
			current = { ...current, [key]: before };
			toasts.error("Couldn't change recording", e);
		}
	}
</script>

{#if only}
	{const row = $derived(ROWS.find((r) => r.key === only)!)}
	<span class="rec">
		<span aria-hidden="true">Recording</span><Switch
			label="Recording"
			checked={current[row.key]}
			onchange={(v) => set(row.key, v)}
		/>
	</span>
{:else}
	<Panel title="Record more detail" id="record-title">
		<ul>
			{#each ROWS as row (row.key)}
				<li>
					<div>
						<strong id="rec-{row.key}">{row.label}</strong>
						<p>{row.help}</p>
					</div>
					<Switch label={row.label} checked={current[row.key]} onchange={(v) => set(row.key, v)} />
				</li>
			{/each}
		</ul>
		<p class="foot">
			{RETENTION.searches}
			{RETENTION.streams} Turn these on while chasing a problem.
		</p>
	</Panel>
{/if}

<style>
	ul {
		list-style: none;
		padding: 0;
		display: grid;
		gap: 14px;
	}
	li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
	}
	strong {
		font-weight: 650;
	}
	p {
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
	.rec {
		display: inline-flex;
		align-items: center;
		gap: 10px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.foot {
		margin-top: 16px;
	}
</style>
