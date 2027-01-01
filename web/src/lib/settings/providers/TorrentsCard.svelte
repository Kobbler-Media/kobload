<script lang="ts">
	import { untrack } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import { advanced, SectionCard, SettingRow, Switch, toasts } from '@koblibs/ui';
	import { saveTorrentSettings, type TorrentSettings } from '#lib/api/torrents.js';
	import { STREAM_WITH, torrentDraft, torrentPayload } from './torrents.js';

	let { settings }: { settings: TorrentSettings } = $props();

	let d = $state(untrack(() => torrentDraft(settings)));
	let saving = $state(false);
	const changed = $derived(JSON.stringify(d) !== JSON.stringify(torrentDraft(settings)));
	const choice = $derived(STREAM_WITH.find((s) => s.value === d.stream_with));
	const id = $props.id();

	async function save() {
		saving = true;
		try {
			d = torrentDraft(await saveTorrentSettings(torrentPayload(d)));
			toasts.show('Saved torrents');
			await refreshAll();
		} catch (e) {
			toasts.error("Couldn't save torrents", e);
		} finally {
			saving = false;
		}
	}
</script>

<SectionCard
	id="torrents"
	title="Torrents"
	help="Plays and downloads torrents straight from the people sharing them, without a debrid service."
>
	<SettingRow label="Play torrents with" help={choice?.help} forId="{id}-with">
		<select id="{id}-with" class="select" bind:value={d.stream_with}>
			{#each STREAM_WITH as s (s.value)}<option value={s.value}>{s.label}</option>{/each}
		</select>
	</SettingRow>
	{#if d.stream_with !== 'transmission'}
		<SettingRow
			label="Use the built-in engine for"
			help={d.streaming_only
				? 'Downloads from public sites go to Transmission.'
				: 'Downloads from public sites use the engine and the VPN too. Usenet still goes first if you set it to.'}
			forId="{id}-for"
		>
			<select id="{id}-for" class="select" bind:value={d.streaming_only}>
				<option value={false}>Streaming and downloads</option>
				<option value={true}>Streaming only</option>
			</select>
		</SettingRow>
		{#if !d.streaming_only}
			<SettingRow
				label="Download from the torrent index too"
				help="The index is what bitmagnet and public lists have found. Only torrents with at least 3 seeders right now are taken. Streaming and debrid use it either way."
			>
				<Switch
					checked={d.index_downloads}
					label="Download from the torrent index too"
					onchange={(v) => (d.index_downloads = v)}
				/>
			</SettingRow>
		{/if}
	{/if}
	<SettingRow
		label="Fastest download"
		help="MB a second for the built-in engine. Empty is no limit."
		forId="{id}-down"
	>
		<input
			id="{id}-down"
			class="input n"
			type="number"
			min="0"
			step="any"
			placeholder="No limit"
			bind:value={d.down}
		/>
	</SettingRow>
	<SettingRow
		label="Fastest upload"
		help="MB a second. Peers send more to those who share, so leave some."
		forId="{id}-up"
	>
		<input
			id="{id}-up"
			class="input n"
			type="number"
			min="0"
			step="any"
			placeholder="No limit"
			bind:value={d.up}
		/>
	</SettingRow>
	<SettingRow
		label="Keep streamed torrents for"
		help="Days after they were last played."
		forId="{id}-days"
	>
		<input id="{id}-days" class="input n" type="number" min="1" step="1" bind:value={d.days} />
	</SettingRow>
	{#if advanced.on}
		<SettingRow
			label="Seed until this ratio"
			help="Torrents on the built-in engine stop at this ratio or after the time below, whichever comes first, unless their site has seeding rules of its own."
			forId="{id}-ratio"
		>
			<input
				id="{id}-ratio"
				class="input n"
				type="number"
				min="0"
				step="any"
				placeholder="No limit"
				bind:value={d.ratio}
			/>
		</SettingRow>
		<SettingRow label="Seed for at most" help="Hours." forId="{id}-hours">
			<input
				id="{id}-hours"
				class="input n"
				type="number"
				min="0"
				step="any"
				placeholder="No limit"
				bind:value={d.hours}
			/>
		</SettingRow>
		<SettingRow
			label="Extra trackers"
			help="One per line. Asked about every public torrent, and for how many people share it."
			forId="{id}-trackers"
		>
			<textarea id="{id}-trackers" class="input trackers" rows="6" bind:value={d.trackers}
			></textarea>
		</SettingRow>
	{/if}
	{#if changed}
		<div class="save">
			<button type="button" class="btn btn-primary" disabled={saving} onclick={save}>Save</button>
		</div>
	{/if}
</SectionCard>

<style>
	.n {
		width: 130px;
	}
	.trackers {
		width: min(460px, 100%);
		height: auto;
		padding-block: 8px;
		font-size: var(--fs-sm);
	}
	.save {
		display: flex;
		justify-content: flex-end;
		padding-top: 12px;
	}
</style>
