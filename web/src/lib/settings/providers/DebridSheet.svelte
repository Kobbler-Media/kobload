<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import {
		advanced,
		AdvancedBlock,
		Confirm,
		EditorSheet,
		SecretInput,
		SettingRow,
		Switch,
		toasts,
		type Check
	} from '@koblibs/ui';
	import { getCatalog } from '#lib/api/catalog.js';
	import {
		createDebridProvider,
		deleteDebridProvider,
		setupPublicTrackers,
		testDebrid,
		testDebridById,
		updateDebridProvider,
		type DebridProvider
	} from '#lib/api/debrid.js';
	import { maybe } from '#lib/api/load.js';
	import type { CatalogEntry } from '#lib/api/types.js';
	import CatalogPicker from './CatalogPicker.svelte';
	import { Checker } from './checker.svelte.js';
	import ChecksPanel from './ChecksPanel.svelte';
	import {
		DEBRID_TYPES,
		debridDraft,
		debridLabel,
		debridPayload,
		debridProblem,
		debridTicks,
		lastFour,
		needsKey
	} from './debrid.js';
	import Field from './Field.svelte';
	import FieldGrid from './FieldGrid.svelte';

	let {
		provider = null,
		onClose,
		onSaved
	}: { provider?: DebridProvider | null; onClose: () => void; onSaved: () => void } = $props();

	/* The own-engine entries aren't services you sign up to, so the catalogue doesn't list them. */
	const ENGINES: CatalogEntry[] = [
		{
			id: 'usenet',
			name: 'Usenet, own engine',
			kind: 'debrid',
			blurb:
				'Streams usenet releases through the built-in engine, using your usenet accounts. Nothing to paste here.',
			prefill: { provider_type: 'usenet' },
			needs: []
		},
		{
			id: 'torrent',
			name: 'Torrents, no debrid',
			kind: 'debrid',
			blurb:
				'Plays torrents straight from the people sharing them, through the built-in engine and your VPN. Nothing to paste here.',
			prefill: { provider_type: 'torrent' },
			needs: []
		}
	];
	const builtin = (): CatalogEntry[] =>
		DEBRID_TYPES.filter((t) => needsKey(t.value)).map((t) => ({
			id: t.value,
			name: t.label,
			kind: 'debrid',
			blurb: '',
			prefill: { provider_type: t.value },
			needs: [{ key: 'api_key', label: 'API token', secret: true }]
		}));

	const editing = untrack(() => provider);
	let entries = $state<CatalogEntry[]>([]);
	let picked = $state<string | undefined>(editing?.provider_type);
	let entry = $state<CatalogEntry | null>(null);
	let d = $state(untrack(() => ({ ...debridDraft(editing), api_key: '' })));
	let addTrackers = $state(true);
	let removing = $state(false);
	const checker = new Checker();
	const id = $props.id();

	onMount(async () => {
		const cat = (await maybe(getCatalog('debrid')).catch(() => undefined))?.items;
		entries = [...(cat?.length ? cat : builtin()), ...ENGINES];
		if (editing) entry = entries.find((e) => e.id === editing.provider_type) ?? null;
	});

	function pick(e: CatalogEntry | null) {
		if (!e) return;
		entry = e;
		picked = e.id;
		const type = String(e.prefill.provider_type ?? e.id);
		d = debridDraft(null, type, e.name);
		checker.reset();
	}

	const keyNeeded = $derived(needsKey(d.provider_type));
	const keyHelp = $derived(entry?.needs.find((n) => n.key === 'api_key'));
	/* An untouched key on an existing provider means "keep the saved one". */
	const keyChanged = $derived(!!d.api_key.trim());
	const body = $derived({
		kind: 'debrid' as const,
		catalog_id: entry?.id,
		fields: { provider_type: d.provider_type, api_key: d.api_key.trim() },
		existing_id: editing?.id
	});

	$effect(() => {
		const b = body;
		if (picked && keyNeeded && keyChanged) untrack(() => checker.schedule(b));
	});

	const testOld = async (): Promise<Check[]> =>
		debridTicks(
			editing && !keyChanged
				? await testDebridById(editing.id)
				: await testDebrid({ provider_type: d.provider_type, api_key: d.api_key.trim() })
		);

	async function submit() {
		if (!picked) throw new Error('Pick a service.');
		const problem =
			editing && !keyChanged ? (d.name.trim() ? '' : 'Give it a name.') : debridProblem(d);
		if (problem) throw new Error(problem);
		if (keyNeeded && keyChanged) {
			const ok = await checker.run(body);
			if (ok === false) throw new Error("The service didn't accept that token.");
		}
		const payload = debridPayload(d);
		if (editing) {
			const { name, provider_type, enabled, priority } = payload;
			await updateDebridProvider(
				editing.id,
				keyChanged ? payload : { name, provider_type, enabled, priority }
			);
			toasts.show(`Saved ${d.name}`);
		} else {
			await createDebridProvider(payload);
			toasts.show(`Added ${d.name}`);
			if (addTrackers && keyNeeded) {
				try {
					const r = await setupPublicTrackers();
					toasts.show(
						r.created
							? `Added ${r.created} public torrent sites for streaming`
							: 'The public torrent sites were already there'
					);
				} catch (e) {
					toasts.error("Couldn't add the public torrent sites", e);
				}
			}
		}
		onSaved();
	}

	async function remove() {
		if (!editing) return;
		await deleteDebridProvider(editing.id);
		toasts.show(`Removed ${editing.name}`);
		onSaved();
	}
</script>

<EditorSheet
	title={editing ? editing.name : 'Add a debrid service'}
	subtitle={editing
		? debridLabel(editing.provider_type)
		: 'Plays torrents a service already holds, straight away.'}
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
		{#if !editing}
			<CatalogPicker
				items={entries}
				bind:value={picked}
				label="Debrid service"
				other={null}
				onpick={pick}
			/>
		{/if}

		{#if picked}
			{#if entry?.blurb}<p class="aside">{entry.blurb}</p>{/if}
			<FieldGrid>
				<Field label="Name" forId="{id}-name">
					<input id="{id}-name" class="input" bind:value={d.name} />
				</Field>
				{#if keyNeeded}
					<Field label={keyHelp?.label ?? 'API token'} forId="{id}-key">
						<SecretInput
							id="{id}-key"
							bind:value={d.api_key}
							placeholder={editing
								? `Saved, ${lastFour(editing.last4)}. Paste a new one to replace it`
								: ''}
						/>
						{#snippet help()}
							{#if keyHelp?.help}{keyHelp.help}{/if}
							{#if keyHelp?.help_url}<a
									href={keyHelp.help_url}
									target="_blank"
									rel="external noreferrer"
								>
									Open {entry?.name}
								</a>{/if}
						{/snippet}
					</Field>
				{:else}
					<p class="aside wide">
						{d.provider_type === 'torrent'
							? 'How torrents play is set under Torrent streaming and VPN.'
							: 'Add your accounts under Usenet accounts; this entry lets streams use them.'}
					</p>
				{/if}
			</FieldGrid>

			{#if !editing && keyNeeded}
				<SettingRow
					label="Add the public torrent sites too"
					help="About a dozen public sites, used only to find things this service can stream straight away."
				>
					<Switch
						checked={addTrackers}
						label="Add the public torrent sites too"
						onchange={(v) => (addTrackers = v)}
					/>
				</SettingRow>
			{/if}
			<SettingRow
				label="Use this service"
				help="Turned off, kobload doesn't stream or download through it."
			>
				<Switch checked={d.enabled} label="Use this service" onchange={(v) => (d.enabled = v)} />
			</SettingRow>

			{#if keyNeeded}
				<ChecksPanel
					{checker}
					title="What {entry?.name ?? 'the service'} told us"
					run={() => void checker.run(body)}
					test={testOld}
				/>
			{/if}

			<AdvancedBlock>
				<Field
					label="Order"
					forId="{id}-prio"
					help="With more than one service, higher goes first."
				>
					<input id="{id}-prio" class="input" type="number" bind:value={d.priority} />
				</Field>
			</AdvancedBlock>
		{/if}
	</div>
</EditorSheet>

{#if removing && editing}
	<Confirm
		title="Remove {editing.name}?"
		message="Streams and downloads stop using it. Your account with the service is not touched."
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
	.wide {
		grid-column: 1 / -1;
	}
	.danger {
		color: var(--err);
	}
</style>
