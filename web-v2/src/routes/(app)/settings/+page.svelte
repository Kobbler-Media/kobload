<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import Globe from '@lucide/svelte/icons/globe';
	import HardDrive from '@lucide/svelte/icons/hard-drive-download';
	import Link2 from '@lucide/svelte/icons/link-2';
	import Plus from '@lucide/svelte/icons/plus';
	import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
	import Star from '@lucide/svelte/icons/star';
	import { advanced, SettingsSearch, Switch } from '@koblibs/ui';
	import type { SettingsSectionId } from '#lib/api/types.js';
	import AdvancedLinks from '#lib/settings/AdvancedLinks.svelte';
	import HubCard from '#lib/settings/HubCard.svelte';
	import { onCount, type HubRow } from '#lib/settings/hub.js';
	import { hubHref, hubPlace, searchHub } from '#lib/settings/hub-search.js';
	import AddDownloaderMenu from '#lib/settings/providers/AddDownloaderMenu.svelte';
	import ClientSheet from '#lib/settings/providers/ClientSheet.svelte';
	import DebridSheet from '#lib/settings/providers/DebridSheet.svelte';
	import IndexerSheet from '#lib/settings/providers/IndexerSheet.svelte';
	import UsenetSheet from '#lib/settings/providers/UsenetSheet.svelte';
	import { appPath, link } from '#lib/shell/link.js';

	let { data } = $props();

	let adding = $state<'sources' | 'usenet' | 'debrid' | 'app' | null>(null);

	const rows = (id: SettingsSectionId): HubRow[] =>
		data.sections.find((s) => s.id === id)?.rows ?? [];
	const sourceHelp = $derived(
		['Sites kobload searches for releases.', onCount(rows('sources'))].filter(Boolean).join(' ')
	);

	async function saved() {
		adding = null;
		await refreshAll();
	}

	const search = {
		search: async (q: string, n: number) => searchHub(q, n),
		href: hubHref,
		place: hubPlace,
		go: (href: string) => void goto(appPath(href))
	};
</script>

<svelte:head><title>Settings · kobload</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Settings</h1>
			<p class="muted">Where kobload looks, how it downloads and what it picks.</p>
		</div>
		<div class="head-tools">
			<div class="find"><SettingsSearch {...search} compact /></div>
			<label class="adv">
				<span>Advanced</span>
				<Switch
					checked={advanced.on}
					label="Show advanced settings"
					onchange={(v) => advanced.set(v)}
				/>
			</label>
		</div>
	</header>

	<div class="grid">
		<div class="col">
			<HubCard
				id="sources"
				title="Where we look"
				help={sourceHelp}
				rows={rows('sources')}
				empty="Nowhere to search yet"
			>
				{#snippet icon()}<Globe size={20} />{/snippet}
				{#snippet action()}
					<button type="button" class="btn btn-quiet btn-sm" onclick={() => (adding = 'sources')}>
						<Plus size={16} aria-hidden="true" /> Add
					</button>
				{/snippet}
			</HubCard>
			<HubCard
				id="rules"
				title="What we pick"
				help="Rules for choosing between releases."
				rows={rows('rules')}
			>
				{#snippet icon()}<Star size={20} />{/snippet}
			</HubCard>
		</div>
		<div class="col">
			<HubCard
				id="downloaders"
				title="How we download"
				help="Usenet accounts, debrid and download apps."
				rows={rows('downloaders')}
				empty="Nothing to download with yet"
			>
				{#snippet icon()}<HardDrive size={20} />{/snippet}
				{#snippet action()}<AddDownloaderMenu quiet onpick={(k) => (adding = k)} />{/snippet}
			</HubCard>
			<HubCard
				id="connections"
				title="Connections"
				help="Apps that use kobload, and who can sign in."
				rows={rows('connections')}
			>
				{#snippet icon()}<Link2 size={20} />{/snippet}
				{#snippet action()}
					<a class="btn btn-quiet btn-sm" href={link('/settings/connections')}>
						<Plus size={16} aria-hidden="true" /> Add
					</a>
				{/snippet}
			</HubCard>
		</div>
	</div>

	{#if advanced.on}
		<section class="advanced" aria-labelledby="adv-h">
			<h2 id="adv-h">
				<SlidersHorizontal size={16} aria-hidden="true" /> Advanced
				<span>Shown because Advanced is on. Most people never need these.</span>
			</h2>
			<AdvancedLinks />
		</section>
	{/if}

	<p class="setup"><a href={link('/setup')}>Run first-time setup again</a></p>
</div>

{#if adding === 'sources'}
	<IndexerSheet onClose={() => (adding = null)} onSaved={saved} />
{:else if adding === 'usenet'}
	<UsenetSheet onClose={() => (adding = null)} onSaved={saved} />
{:else if adding === 'debrid'}
	<DebridSheet onClose={() => (adding = null)} onSaved={saved} />
{:else if adding === 'app'}
	<ClientSheet onClose={() => (adding = null)} onSaved={saved} />
{/if}

<style>
	.page-head {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 16px;
		flex-wrap: wrap;
		margin-bottom: 24px;
	}
	.head-tools {
		display: flex;
		align-items: center;
		justify-content: flex-end;
		gap: 16px;
		flex: 1 1 420px;
	}
	.find {
		flex: 0 1 300px;
		min-width: 0;
	}
	.adv {
		display: flex;
		align-items: center;
		gap: 10px;
		font-weight: 600;
		color: var(--text-md);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 20px;
		align-items: start;
	}
	.col {
		display: flex;
		flex-direction: column;
		gap: 20px;
		min-width: 0;
	}
	.advanced {
		margin-top: 32px;
	}
	.advanced h2 {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
		margin: 0 0 12px;
		font-family: var(--font);
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--action);
	}
	.advanced h2 span {
		text-transform: none;
		letter-spacing: 0;
		font-weight: 400;
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.setup {
		margin-top: 24px;
		font-size: var(--fs-sm);
	}
	.setup a {
		color: var(--text-lo);
		text-decoration: underline;
		text-underline-offset: 3px;
		display: inline-flex;
		min-height: var(--hit);
		align-items: center;
	}
	@media (max-width: 1100px) {
		.grid {
			grid-template-columns: 1fr;
		}
	}
	@media (max-width: 600px) {
		.head-tools {
			flex-wrap: wrap;
			justify-content: flex-start;
		}
		.find {
			flex: 1 1 100%;
		}
	}
</style>
