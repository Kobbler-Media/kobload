<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import { advanced, Confirm, EditorSheet, SettingRow, Switch, toasts } from '@koblibs/ui';
	import { getCatalog } from '#lib/api/catalog.js';
	import {
		createClient,
		deleteClient,
		listClientTypes,
		testClient,
		updateClient,
		type ClientType,
		type DownloadClient
	} from '#lib/api/clients.js';
	import { listDebridProviders, type DebridProvider } from '#lib/api/debrid.js';
	import { maybe } from '#lib/api/load.js';
	import type { CatalogEntry } from '#lib/api/types.js';
	import CatalogPicker from './CatalogPicker.svelte';
	import { Checker } from './checker.svelte.js';
	import ChecksPanel from './ChecksPanel.svelte';
	import { testTicks } from './checks.js';
	import {
		TORRENT_ENGINE,
		clientDraft,
		clientPayload,
		clientProblem,
		clientTestBody,
		switchType
	} from './client.js';
	import DynamicField from './DynamicField.svelte';
	import Field from './Field.svelte';
	import FieldGrid from './FieldGrid.svelte';

	let {
		client = null,
		clients = [],
		onClose,
		onSaved
	}: {
		client?: DownloadClient | null;
		clients?: DownloadClient[];
		onClose: () => void;
		onSaved: () => void;
	} = $props();

	const editing = untrack(() => client);
	let types = $state<ClientType[]>([]);
	let catalog = $state<CatalogEntry[]>([]);
	let debrid = $state<DebridProvider[]>([]);
	let picked = $state<string | undefined>(editing ? 'other' : undefined);
	let entry = $state<CatalogEntry | null>(null);
	let d = $state(
		untrack(() => clientDraft(editing, editing?.client_type ?? 'transmission', [], []))
	);
	let removing = $state(false);
	const checker = new Checker();
	const id = $props.id();

	onMount(async () => {
		const quiet = <T,>(p: Promise<T>) => maybe(p).catch(() => undefined);
		const [t, cat, deb] = await Promise.all([
			quiet(listClientTypes()),
			editing ? undefined : quiet(getCatalog('app')),
			quiet(listDebridProviders())
		]);
		types = t ?? [];
		catalog = cat?.items ?? [];
		debrid = deb ?? [];
		if (!editing && !catalog.length) pick(null);
	});

	function pick(e: CatalogEntry | null) {
		entry = e;
		picked = e?.id ?? 'other';
		const typeId = String(e?.prefill.client_type ?? 'transmission');
		d = clientDraft(null, typeId, types, clients, e?.prefill ?? {});
		checker.reset();
	}

	const type = $derived(types.find((t) => t.id === d.client_type));
	const body = $derived({
		kind: 'app' as const,
		catalog_id: entry?.id,
		fields: clientTestBody(d, type),
		existing_id: editing?.id
	});
	const ready = $derived(!clientProblem(d, type));

	/* An editor that was only opened isn't checked: each check costs the site an API call. */
	let untouched: string | null = null;
	$effect(() => {
		const b = body;
		const key = JSON.stringify(b);
		untouched ??= editing ? key : '';
		if (key === untouched) return;
		if (picked && ready && d.client_type !== 'usenet') untrack(() => checker.schedule(b));
	});

	const testOld = async () => testTicks(await testClient(clientTestBody(d, type)), 'It answered');

	async function submit() {
		const problem = clientProblem(d, type);
		if (problem) throw new Error(problem);
		if (d.client_type !== 'usenet') {
			const ok = await checker.run(body);
			if (ok === false) throw new Error("kobload couldn't reach it with these details.");
		}
		const payload = clientPayload(d, type);
		if (editing) await updateClient(editing.id, payload);
		else await createClient(payload);
		toasts.show(editing ? `Saved ${d.name}` : `Added ${d.name}`);
		onSaved();
	}

	async function remove() {
		if (!editing) return;
		await deleteClient(editing.id);
		toasts.show(`Removed ${editing.name}`);
		onSaved();
	}
</script>

<EditorSheet
	title={editing ? editing.name : 'Add a download app'}
	subtitle={editing ? type?.name : 'What fetches the files once kobload has picked a release.'}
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
		{#if !editing && catalog.length}
			<CatalogPicker
				items={catalog}
				bind:value={picked}
				label="Download app"
				onpick={pick}
				other={{ id: 'other', name: 'Something else', sub: 'Every app kobload can drive' }}
			/>
		{/if}

		{#if picked}
			{#if entry?.blurb}<p class="aside">{entry.blurb}</p>{/if}
			<FieldGrid>
				<Field label="Name" forId="{id}-name">
					<input id="{id}-name" class="input" bind:value={d.name} />
				</Field>
				{#if !entry}
					<Field label="Kind" forId="{id}-type">
						<select
							id="{id}-type"
							class="select"
							value={d.client_type}
							onchange={(e) => (d = switchType(d, e.currentTarget.value, types, clients))}
							disabled={!!editing}
						>
							{#each types as t (t.id)}<option value={t.id}>{t.name} ({t.protocol})</option>{/each}
						</select>
					</Field>
				{/if}
				{#each type?.fields ?? [] as f (f.name)}
					{#if d.client_type === 'debrid' && f.name === 'api_key'}
						<Field label="Debrid service" forId="{id}-deb">
							<select id="{id}-deb" class="select" bind:value={d.fields.api_key}>
								<option value="">Pick one</option>
								{#each debrid as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
							</select>
						</Field>
					{:else}
						<DynamicField
							field={{
								label: f.label,
								type: f.field_type === 'checkbox' ? 'checkbox' : f.field_type,
								placeholder: f.placeholder
							}}
							value={d.fields[f.name] ?? ''}
							onchange={(v) => (d.fields = { ...d.fields, [f.name]: v })}
						/>
					{/if}
				{/each}
			</FieldGrid>
			<div>
				{#if d.client_type !== TORRENT_ENGINE}
					<SettingRow
						label="Default for {type?.protocol ?? 'its kind'}"
						help="New downloads of this kind go here unless something says otherwise."
					>
						<Switch checked={d.is_default} label="Default" onchange={(v) => (d.is_default = v)} />
					</SettingRow>
					<SettingRow
						label="Remove once Kobbler has it"
						help="Deletes the download from the app after Kobbler imports it. On by default for usenet."
					>
						<Switch
							checked={d.delete_after_import}
							label="Remove once Kobbler has it"
							onchange={(v) => (d.delete_after_import = v)}
						/>
					</SettingRow>
				{/if}
				<SettingRow label="Use this app" help="Turned off, nothing new is sent to it.">
					<Switch checked={d.enabled} label="Use this app" onchange={(v) => (d.enabled = v)} />
				</SettingRow>
			</div>
			{#if d.client_type !== 'usenet'}
				<ChecksPanel {checker} run={() => void checker.run(body)} test={testOld} />
			{/if}
		{/if}
	</div>
</EditorSheet>

{#if removing && editing}
	<Confirm
		title="Remove {editing.name}?"
		message="kobload stops sending downloads to it. What's already in the app stays there."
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
	.danger {
		color: var(--err);
	}
</style>
