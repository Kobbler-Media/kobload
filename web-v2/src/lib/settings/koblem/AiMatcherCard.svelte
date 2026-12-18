<script lang="ts">
	import { untrack } from 'svelte';
	import { CheckList, SectionCard, SettingRow, Switch, toasts, type Check } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import { saveKoblemSettings, testKoblem, type KoblemSettings } from '#lib/api/koblem.js';
	import { testTicks } from './koblem.js';

	let { settings }: { settings: KoblemSettings } = $props();

	let url = $state(untrack(() => settings.service_url ?? ''));
	let enabled = $state(untrack(() => settings.enabled));
	let saving = $state(false);
	let testing = $state(false);
	let ticks = $state<Check[]>([]);
	const dirty = $derived(
		url.trim() !== (settings.service_url ?? '') || enabled !== settings.enabled
	);

	async function save() {
		if (enabled && !url.trim()) {
			toasts.show('Add koblem’s address before turning it on.');
			return;
		}
		saving = true;
		try {
			await saveKoblemSettings({ service_url: url.trim() || null, enabled });
			await invalidateAll();
			toasts.show(enabled ? 'AI matcher on' : 'AI matcher saved');
		} catch (e) {
			toasts.error("Couldn't save the AI matcher", e);
		} finally {
			saving = false;
		}
	}

	async function test() {
		testing = true;
		ticks = [{ state: 'pending', title: 'Asking koblem…' }];
		try {
			ticks = testTicks(await testKoblem(url.trim()));
		} catch (e) {
			ticks = [
				{
					state: 'err',
					title: "Couldn't run the test",
					body: e instanceof Error ? e.message : undefined
				}
			];
		} finally {
			testing = false;
		}
	}
</script>

<SectionCard
	id="ai-matcher"
	title="AI matcher"
	help="Asks koblem when a release name is hard to read. Adds up to 5 s to a search."
>
	<SettingRow
		label="Ask koblem about hard names"
		help="Only names the usual matching isn't sure about are sent."
		field="koblem.enabled"
	>
		<Switch checked={enabled} label="Ask koblem about hard names" onchange={(v) => (enabled = v)} />
	</SettingRow>
	<SettingRow
		label="koblem's address"
		help="Where koblem runs, with its port."
		field="koblem.service_url"
		forId="koblem-url"
	>
		<input
			id="koblem-url"
			class="input"
			type="url"
			bind:value={url}
			placeholder="http://koblem:8090"
		/>
	</SettingRow>
	{#if ticks.length}<div class="ticks"><CheckList items={ticks} /></div>{/if}
	{#snippet footer()}
		<button class="btn btn-quiet" disabled={testing || !url.trim()} onclick={test}>
			{testing ? 'Testing…' : 'Test'}
		</button>
		<button class="btn btn-primary" disabled={saving || !dirty} onclick={save}>
			{saving ? 'Saving…' : 'Save'}
		</button>
	{/snippet}
</SectionCard>

<style>
	.ticks {
		margin-top: 8px;
	}
	.input {
		width: min(340px, 100%);
	}
</style>
