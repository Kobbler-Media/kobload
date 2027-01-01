<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import {
		advanced,
		AdvancedBlock,
		ChipSelect,
		Confirm,
		EditorSheet,
		SecretInput,
		Segmented,
		SettingRow,
		Switch,
		TagInput,
		toasts,
		type Check
	} from '@koblibs/ui';
	import { getCatalog } from '#lib/api/catalog.js';
	import { listClients, type DownloadClient } from '#lib/api/clients.js';
	import {
		createIndexer,
		deleteIndexer,
		listDefinitions,
		listIndexerHandlers,
		resetIndexerHealth,
		testIndexer,
		testProwlarr,
		updateIndexer,
		type Definition,
		type IndexerHandler,
		type IndexerSource
	} from '#lib/api/indexers.js';
	import { maybe } from '#lib/api/load.js';
	import { listMediaTypes, type MediaType } from '#lib/api/media-types.js';
	import type { CatalogEntry, CatalogKind } from '#lib/api/types.js';
	import CatalogPicker from './CatalogPicker.svelte';
	import { Checker } from './checker.svelte.js';
	import { TORRENT_ENGINE } from './client.js';
	import ChecksPanel from './ChecksPanel.svelte';
	import { filledIn, testTicks } from './checks.js';
	import DynamicField from './DynamicField.svelte';
	import Field from './Field.svelte';
	import FieldGrid from './FieldGrid.svelte';
	import FilledIn from './FilledIn.svelte';
	import {
		accessOptions,
		appsFor,
		DEBRID_MODES,
		FALLBACK_HANDLERS,
		handlerConfig,
		indexerDraft,
		indexerPayload,
		indexerProblem,
		isPrivateSite,
		needValue,
		SEARCH_MODES,
		setNeed,
		TESTABLE,
		usesSchema,
		withApp,
		withDefaults
	} from './indexer.js';

	let {
		source = null,
		onClose,
		onSaved
	}: {
		source?: IndexerSource | null;
		onClose: () => void;
		onSaved: (created?: IndexerSource) => void;
	} = $props();

	const editing = untrack(() => source);
	let handlers = $state<IndexerHandler[]>(FALLBACK_HANDLERS);
	let definitions = $state<Definition[]>([]);
	let mediaTypes = $state<MediaType[]>([]);
	let clients = $state<DownloadClient[]>([]);
	let catalogs = $state<Record<'indexer' | 'torrent_site', CatalogEntry[]>>({
		indexer: [],
		torrent_site: []
	});
	let tab = $state<'indexer' | 'torrent_site'>('indexer');
	let picked = $state<string | undefined>(editing ? 'other' : undefined);
	let entry = $state<CatalogEntry | null>(null);
	let d = $state(untrack(() => indexerDraft(editing)));
	let showAll = $state(!!editing);
	let removing = $state(false);
	let savedAnyway = false;
	const checker = new Checker();
	const id = $props.id();

	onMount(async () => {
		const quiet = <T,>(p: Promise<T>) => maybe(p).catch(() => undefined);
		const [h, defs, mts, cs, ix, ts] = await Promise.all([
			quiet(listIndexerHandlers()),
			quiet(listDefinitions()),
			quiet(listMediaTypes()),
			quiet(listClients()),
			editing ? undefined : quiet(getCatalog('indexer')),
			editing ? undefined : quiet(getCatalog('torrent_site'))
		]);
		if (h?.length) handlers = h;
		definitions = defs ?? [];
		mediaTypes = mts ?? [];
		clients = cs ?? [];
		catalogs = { indexer: ix?.items ?? [], torrent_site: ts?.items ?? [] };
		if (!editing && !catalogs.indexer.length && !catalogs.torrent_site.length) pick(null);
		if (editing) {
			d = withDefaults(d, definitions, handlers);
			untouched = null;
		}
	});

	function pick(e: CatalogEntry | null, handler?: string) {
		entry = e;
		picked = e?.id ?? 'other';
		d = withDefaults(
			indexerDraft(null, e?.prefill ?? (handler ? { handler_type: handler } : {}), e?.name ?? ''),
			definitions,
			handlers
		);
		showAll = !e;
		checker.reset();
	}

	const kind = $derived<CatalogKind>(
		entry
			? (entry.kind as CatalogKind)
			: ['cardigann', 'mam', 'torrentday', 'torznab'].includes(d.handler_type)
				? 'torrent_site'
				: 'indexer'
	);
	const def = $derived(
		d.handler_type === 'cardigann' ? definitions.find((x) => x.name === d.definition) : undefined
	);
	const defInfo = $derived(def?.settings.filter((s) => s.setting_type.startsWith('info')) ?? []);
	const defSettings = $derived(
		def?.settings.filter((s) => !s.setting_type.startsWith('info')) ?? []
	);
	const schema = $derived(
		usesSchema(d.handler_type, handlers)
			? (handlers.find((h) => h.id === d.handler_type)?.config_schema.fields ?? [])
			: []
	);
	const needs = $derived(entry?.needs ?? []);
	const ready = $derived(
		needs.length ? needs.every((n) => needValue(d, n.key).trim()) : !indexerProblem(d, handlers)
	);
	const body = $derived({
		kind,
		catalog_id: entry?.id,
		fields: { handler_type: d.handler_type, ...handlerConfig(d, handlers) },
		existing_id: editing?.id
	});

	/* An editor that was only opened isn't checked: each check costs the site an API call. */
	let untouched: string | null = null;
	$effect(() => {
		const b = body;
		const key = JSON.stringify(b);
		untouched ??= editing ? key : '';
		if (key === untouched) return;
		if (picked && ready) untrack(() => checker.schedule(b));
	});

	const testOld = $derived(
		TESTABLE.includes(d.handler_type)
			? async (): Promise<Check[]> =>
					testTicks(
						d.handler_type === 'prowlarr'
							? await testProwlarr({ base_url: d.base_url.trim(), api_key: d.api_key.trim() })
							: await testIndexer(d.handler_type, handlerConfig(d, handlers)),
						'Signed in'
					)
			: undefined
	);

	const typeOptions = $derived(handlers.map((h) => ({ value: h.id, label: h.name })));
	const mediaOptions = $derived(mediaTypes.map((m) => ({ value: m.id, label: m.name })));

	const apps = $derived(appsFor(d, clients));
	const app = $derived(clients.find((c) => c.id === d.download_client_id));
	const risky = $derived(
		app?.client_type === TORRENT_ENGINE && isPrivateSite(d, def?.site_type, editing?.tracker_access)
	);

	function setHandler(v: string) {
		d = withDefaults({ ...withApp(d, ''), handler_type: v }, definitions, handlers);
		checker.reset();
	}

	async function submit() {
		const problem = indexerProblem(d, handlers);
		if (problem) throw new Error(problem);
		const ok = await checker.run(body);
		if (ok === false && !savedAnyway) {
			savedAnyway = true;
			throw new Error("It didn't pass the check. Save again to keep it anyway.");
		}
		const payload = indexerPayload(d, handlers);
		if (editing) {
			await updateIndexer(editing.id, payload);
			toasts.show(`Saved ${d.name}`);
			onSaved();
		} else {
			const created = await createIndexer(payload);
			toasts.show(`Added ${d.name}`);
			onSaved(created);
		}
	}

	async function remove() {
		if (!editing) return;
		await deleteIndexer(editing.id);
		toasts.show(`Removed ${editing.name}`);
		onSaved();
	}

	async function resetHealth() {
		if (!editing) return;
		try {
			await resetIndexerHealth(editing.id);
			toasts.show(`${editing.name}: failures cleared, trying again`);
		} catch (e) {
			toasts.error('Reset failed', e);
		}
	}

	const when = (iso: string | null) => (iso ? new Date(iso).toLocaleString() : 'Never');
	const placeFor = (h: string) => (h === 'prowlarr' ? 'Prowlarr address' : 'Address');
</script>

<EditorSheet
	title={editing ? editing.name : 'Add a place to search'}
	subtitle={editing ? undefined : 'Usenet indexes and torrent sites. Most only need your API key.'}
	submitLabel={editing ? 'Save' : entry ? `Add ${entry.name}` : 'Add'}
	busyLabel="Checking…"
	bottomSheet
	onSubmit={submit}
	{onClose}
>
	{#snippet headerAside()}
		<span class="adv-switch">
			<span aria-hidden="true">Advanced</span><Switch
				checked={advanced.on}
				label="Show advanced settings"
				onchange={(v) => advanced.set(v)}
			/>
		</span>
	{/snippet}
	{#snippet footerStart()}
		{#if editing}<button
				type="button"
				class="btn btn-quiet danger"
				onclick={() => (removing = true)}
			>
				Remove
			</button>{/if}
	{/snippet}

	<div class="stack wide">
		{#if !editing && (catalogs.indexer.length || catalogs.torrent_site.length)}
			<Segmented
				options={[
					{ value: 'indexer', label: 'Usenet indexes' },
					{ value: 'torrent_site', label: 'Torrent sites' }
				]}
				bind:value={tab}
				label="Kind of site"
			/>
			{#key tab}
				<CatalogPicker
					items={catalogs[tab]}
					bind:value={picked}
					label={tab === 'indexer' ? 'Usenet index' : 'Torrent site'}
					placeholder={tab === 'indexer' ? 'Search usenet indexes' : 'Search torrent sites'}
					onpick={(e) => pick(e)}
				/>
			{/key}
			<p class="aside">
				Already use Prowlarr?
				<button type="button" class="link" onclick={() => pick(null, 'prowlarr')}>
					Connect it
				</button>, then move its sites over.
			</p>
		{/if}

		{#if picked}
			{#if entry && !showAll}
				<FieldGrid>
					{#each needs as n (n.key)}
						<Field label={n.label} forId="{id}-{n.key}" wide>
							{#if n.secret}
								<SecretInput
									id="{id}-{n.key}"
									value={needValue(d, n.key)}
									oninput={(v) => (d = setNeed(d, n.key, v))}
								/>
							{:else}
								<input
									id="{id}-{n.key}"
									class="input"
									autocomplete="off"
									value={needValue(d, n.key)}
									oninput={(e) => (d = setNeed(d, n.key, e.currentTarget.value))}
								/>
							{/if}
							{#snippet help()}
								{#if n.help}{n.help}{/if}
								{#if n.help_url}<a href={n.help_url} target="_blank" rel="external noreferrer">
										Open {entry?.name}
									</a>{/if}
							{/snippet}
						</Field>
					{/each}
				</FieldGrid>
				{#if entry.blurb}<p class="aside">{entry.blurb}</p>{/if}
				<FilledIn name={entry.name} rows={filledIn(entry)} bind:open={showAll} />
			{/if}

			{#if showAll}
				<FieldGrid>
					<Field label="Name" forId="{id}-name">
						<input id="{id}-name" class="input" bind:value={d.name} />
					</Field>
					<Field label="Kind" forId="{id}-type">
						<select
							id="{id}-type"
							class="select"
							value={d.handler_type}
							onchange={(e) => setHandler(e.currentTarget.value)}
						>
							{#each typeOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
						</select>
					</Field>

					{#if ['prowlarr', 'newznab', 'torznab'].includes(d.handler_type)}
						<Field label={placeFor(d.handler_type)} forId="{id}-url">
							<input id="{id}-url" class="input" bind:value={d.base_url} placeholder="https://" />
						</Field>
						<Field label="API key" forId="{id}-key">
							<SecretInput id="{id}-key" bind:value={d.api_key} />
						</Field>
					{/if}

					{#if d.handler_type === 'torznab'}
						<Field
							label="Tracker"
							wide
							help="Private torrents go to Transmission unless you pick another download app under Advanced. Automatic goes by what the feed says, and public if it doesn't say."
						>
							<Segmented
								options={accessOptions(editing?.tracker_access)}
								bind:value={d.access}
								label="Tracker"
							/>
						</Field>
					{/if}

					{#if d.handler_type === 'cardigann'}
						<Field label="Site" forId="{id}-def" wide help={def?.description}>
							<select
								id="{id}-def"
								class="select"
								value={d.definition}
								onchange={(e) =>
									(d = withDefaults(
										{ ...d, definition: e.currentTarget.value },
										definitions,
										handlers
									))}
							>
								<option value="">Pick a site</option>
								{#each definitions as x (x.name)}<option value={x.name}>{x.name}</option>{/each}
							</select>
						</Field>
						{#each defInfo as info (info.name)}
							<div class="info">
								{#if info.label}<strong>{info.label}</strong>{/if}
								<p>{info.default || info.info_description}</p>
							</div>
						{/each}
						{#each defSettings as st (st.name)}
							<DynamicField
								field={{
									label: st.label ?? st.name,
									type: st.setting_type,
									options: st.options
								}}
								value={d.settings[st.name] ?? ''}
								onchange={(v) => (d.settings = { ...d.settings, [st.name]: v })}
							/>
						{/each}
					{/if}

					{#each schema as f (f.name)}
						<DynamicField
							field={f}
							value={d.dynamic[f.name] ?? ''}
							onchange={(v) => (d.dynamic = { ...d.dynamic, [f.name]: v })}
						/>
					{/each}

					{#if ['newznab', 'torznab', 'cardigann'].includes(d.handler_type)}
						<Field label="Look for new releases every (minutes)" forId="{id}-poll">
							<input
								id="{id}-poll"
								class="input"
								type="number"
								min="1"
								bind:value={d.poll_interval_minutes}
							/>
						</Field>
					{/if}
				</FieldGrid>
			{/if}

			{#if mediaOptions.length}
				<Field label="Use it for" help="Nothing picked means everything it supports.">
					<ChipSelect options={mediaOptions} bind:value={d.media_type_ids} label="Use it for" />
				</Field>
			{/if}

			{#if showAll}
				<SettingRow label="Use this site" help="Turned off, kobload doesn't search it.">
					<Switch checked={d.enabled} label="Use this site" onchange={(v) => (d.enabled = v)} />
				</SettingRow>
			{/if}

			<ChecksPanel
				{checker}
				title={entry ? `What ${entry.name} told us` : undefined}
				run={() => void checker.run(body)}
				test={testOld}
			/>

			<AdvancedBlock>
				<FieldGrid>
					<Field
						label="Order"
						forId="{id}-prio"
						help="Higher goes first, and gets the grab when several list the same release."
					>
						<input id="{id}-prio" class="input" type="number" bind:value={d.priority} />
					</Field>
					<Field
						label="Searches a day"
						forId="{id}-limit"
						help="Empty or 0 means no limit. The site's own limit is read when it's checked."
					>
						<input
							id="{id}-limit"
							class="input"
							type="number"
							min="0"
							bind:value={d.api_limit_daily}
							placeholder="No limit"
						/>
					</Field>
				</FieldGrid>
				<SettingRow
					label="Slow down at 90%"
					help="Background searches pause near the daily limit, so new episodes still get found."
				>
					<Switch
						checked={d.auto_throttle}
						label="Slow down at 90%"
						onchange={(v) => (d.auto_throttle = v)}
					/>
				</SettingRow>
				<Field
					label="Use it for"
					help="New releases = its feed. Searching = looking back for older things."
				>
					<Segmented options={SEARCH_MODES} bind:value={d.search_mode} label="Search mode" />
				</Field>
				<Field
					label="Streaming"
					help="Never: only for downloads. Streaming only: used to find something to play, and never for downloads."
				>
					<Segmented options={DEBRID_MODES} bind:value={d.debrid_mode} label="Streaming" />
				</Field>
				<Field
					label="Categories it searches"
					help="Category numbers. Empty uses the defaults in Media types and categories."
				>
					<TagInput bind:tags={d.category_ids} label="Category numbers" placeholder="e.g. 5040" />
				</Field>
				{#if apps.length}
					<Field
						label="Download with"
						forId="{id}-app"
						help={d.download_client_id
							? 'Takes everything from this site, for downloads and for streaming.'
							: 'The built-in engine for public torrents, Transmission for private ones, or as you set it under Torrents.'}
					>
						<select
							id="{id}-app"
							class="select"
							bind:value={() => d.download_client_id, (v) => (d = withApp(d, v))}
						>
							{#each apps as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
						</select>
					</Field>
					{#if risky}
						<p class="risk" role="note">
							Check this site's rules first. Many private sites only allow certain apps. The
							built-in engine always says what it is, so the site could turn it away or warn your
							account.
							{#if !d.skip_vpn}
								Some sites don't allow VPNs, and few peers can reach you through one, so a seeding
								time is easier to meet than a ratio.
							{/if}
						</p>
						<SettingRow
							label="Skip the VPN"
							help="This site and everyone sharing its torrents will see your home address. Torrents you already have stay on the connection they started on. To let more peers reach you, forward TCP port 51414 on your router."
						>
							<Switch
								checked={d.skip_vpn}
								label="Skip the VPN"
								onchange={(v) => (d.skip_vpn = v)}
							/>
						</SettingRow>
					{/if}
				{/if}
				<FieldGrid>
					<Field
						label="Seed to ratio"
						forId="{id}-ratio"
						help="Ends at the ratio or the time, whichever comes first. With both empty, the download app's own rules apply."
					>
						<input
							id="{id}-ratio"
							class="input"
							type="number"
							min="0"
							step="0.1"
							bind:value={d.seed_ratio}
							placeholder="Not set"
						/>
					</Field>
					<Field label="Seed for (hours)" forId="{id}-seedt">
						<input
							id="{id}-seedt"
							class="input"
							type="number"
							min="0"
							step="any"
							bind:value={d.seed_hours}
							placeholder="Not set"
						/>
					</Field>
				</FieldGrid>
				{#if editing}
					<dl class="facts">
						<div>
							<dt>Last success</dt>
							<dd>{when(editing.last_success_at)}</dd>
						</div>
						<div>
							<dt>Last checked</dt>
							<dd>{when(editing.last_check_at)}</dd>
						</div>
						<div>
							<dt>Failures in a row</dt>
							<dd>{editing.consecutive_failures}</dd>
						</div>
						<div>
							<dt>Abilities fetched</dt>
							<dd>{when(editing.caps_fetched_at)}</dd>
						</div>
						{#if editing.api_limit_daily}<div>
								<dt>Searches today</dt>
								<dd>{editing.api_calls_today} of {editing.api_limit_daily}</dd>
							</div>{/if}
						{#if editing.last_error}<div>
								<dt>Last error</dt>
								<dd>{editing.last_error}</dd>
							</div>{/if}
					</dl>
					<div>
						<button type="button" class="btn btn-quiet btn-sm" onclick={resetHealth}>
							Reset health and retry
						</button>
					</div>
				{/if}
			</AdvancedBlock>
		{/if}
	</div>
</EditorSheet>

{#if removing && editing}
	<Confirm
		title="Remove {editing.name}?"
		message="kobload stops searching it. Downloads it found stay where they are."
		confirmLabel="Remove"
		onConfirm={remove}
		onCancel={() => (removing = false)}
	/>
{/if}

<style>
	.stack {
		display: flex;
		flex-direction: column;
		gap: 20px;
	}
	.adv-switch {
		display: inline-flex;
		align-items: center;
		gap: 10px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.aside {
		margin: 0;
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.link {
		background: none;
		border: 0;
		padding: 0;
		color: var(--action);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
	}
	.info {
		grid-column: 1 / -1;
		padding: 12px 16px;
		border-radius: var(--r2);
		background: var(--elev2);
		font-size: var(--fs-sm);
	}
	.info p {
		margin: 4px 0 0;
		color: var(--text-md);
	}
	.facts {
		margin: 0;
		font-size: var(--fs-sm);
	}
	.facts div {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 6px 0;
	}
	.facts dt {
		color: var(--text-lo);
	}
	.facts dd {
		margin: 0;
		text-align: right;
		overflow-wrap: anywhere;
	}
	.danger {
		color: var(--err);
	}
	.risk {
		margin: 0;
		padding: 12px 16px;
		border-radius: var(--r2);
		background: var(--elev2);
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
</style>
