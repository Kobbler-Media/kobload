<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import {
		advanced,
		AdvancedBlock,
		Confirm,
		EditorSheet,
		SecretInput,
		Segmented,
		SettingRow,
		Switch,
		toasts
	} from '@koblibs/ui';
	import { getCatalog } from '#lib/api/catalog.js';
	import { maybe } from '#lib/api/load.js';
	import type { CatalogEntry } from '#lib/api/types.js';
	import {
		createUsenetServer,
		deleteUsenetServer,
		testUsenetServer,
		updateUsenetServer,
		type UsenetServer
	} from '#lib/api/usenet.js';
	import CatalogPicker from './CatalogPicker.svelte';
	import { Checker } from './checker.svelte.js';
	import ChecksPanel from './ChecksPanel.svelte';
	import { filledIn, testTicks } from './checks.js';
	import Field from './Field.svelte';
	import FieldGrid from './FieldGrid.svelte';
	import FilledIn from './FilledIn.svelte';
	import {
		endpointChanged,
		networkNote,
		usenetDraft,
		usenetPayload,
		usenetProblem,
		withTls
	} from './usenet.js';

	let {
		server = null,
		servers = [],
		onClose,
		onSaved
	}: {
		server?: UsenetServer | null;
		servers?: UsenetServer[];
		onClose: () => void;
		onSaved: () => void;
	} = $props();

	const editing = untrack(() => server);
	let catalog = $state<CatalogEntry[]>([]);
	let picked = $state<string | undefined>(editing ? 'other' : undefined);
	let entry = $state<CatalogEntry | null>(null);
	let d = $state(untrack(() => usenetDraft(editing)));
	let showAll = $state(!!editing);
	let removing = $state(false);
	let savedAnyway = false;
	const checker = new Checker();
	const id = $props.id();

	onMount(async () => {
		if (editing) return;
		catalog = (await maybe(getCatalog('usenet')).catch(() => undefined))?.items ?? [];
		if (!catalog.length) pick(null);
	});

	function pick(e: CatalogEntry | null) {
		entry = e;
		picked = e?.id ?? 'other';
		d = usenetDraft(null, e?.prefill ?? {}, e?.name ?? '', e?.network);
		const net = networkNote(d, servers);
		if (net) d.priority = net.backupTier;
		showAll = !e;
		checker.reset();
	}

	const net = $derived(networkNote(d, servers, editing?.id));
	const needsPassword = $derived(endpointChanged(d, editing) && !d.password);
	const body = $derived({
		kind: 'usenet' as const,
		catalog_id: entry?.id,
		fields: { ...usenetPayload(d) },
		existing_id: editing?.id
	});
	const ready = $derived(
		!!d.host.trim() &&
			!!d.username.trim() &&
			(!!d.password || (!!editing?.has_password && !endpointChanged(d, editing)))
	);

	/* An editor that was only opened isn't checked: each check costs the site an API call. */
	let untouched: string | null = null;
	$effect(() => {
		const b = body;
		const key = JSON.stringify(b);
		untouched ??= editing ? key : '';
		if (key === untouched) return;
		if (picked && ready) untrack(() => checker.schedule(b));
	});

	const testOld = async () =>
		testTicks(await testUsenetServer(usenetPayload(d), editing?.id), 'Signed in');

	async function submit() {
		const problem = usenetProblem(d, editing);
		if (problem) throw new Error(problem);
		const ok = await checker.run(body);
		if (ok === false && !savedAnyway) {
			savedAnyway = true;
			throw new Error("It didn't pass the check. Save again to keep it anyway.");
		}
		if (editing) await updateUsenetServer(editing.id, usenetPayload(d));
		else await createUsenetServer(usenetPayload(d));
		toasts.show(editing ? `Saved ${d.name}` : `Added ${d.name}`);
		onSaved();
	}

	async function remove() {
		if (!editing) return;
		await deleteUsenetServer(editing.id);
		toasts.show(`Removed ${editing.name}`);
		onSaved();
	}

	const ipOptions = [
		{ value: 'any', label: 'Any' },
		{ value: 'v4', label: 'IPv4' },
		{ value: 'v6', label: 'IPv6' }
	];
</script>

<EditorSheet
	title={editing ? editing.name : 'Add a usenet account'}
	subtitle={editing ? 'Usenet account' : 'Pick your provider and we fill in the server details.'}
	submitLabel={editing ? 'Save' : entry ? `Add ${entry.name}` : 'Add account'}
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
			<CatalogPicker items={catalog} bind:value={picked} label="Usenet provider" onpick={pick} />
		{/if}

		{#if picked}
			{#if entry && !showAll}
				<FieldGrid>
					<Field label="Username" forId="{id}-user">
						<input id="{id}-user" class="input" bind:value={d.username} autocomplete="off" />
					</Field>
					<Field
						label="Password"
						forId="{id}-pass"
						help={entry.needs.find((n) => n.key === 'password')?.help}
					>
						<SecretInput id="{id}-pass" bind:value={d.password} />
					</Field>
				</FieldGrid>
				<FilledIn name={entry.name} rows={filledIn(entry)} note={net?.note} bind:open={showAll} />
			{/if}

			{#if showAll}
				<FieldGrid>
					<Field label="Name" forId="{id}-name">
						<input id="{id}-name" class="input" bind:value={d.name} placeholder="My provider" />
					</Field>
					<Field label="Server" forId="{id}-host">
						<input
							id="{id}-host"
							class="input"
							bind:value={d.host}
							placeholder="news.example.com"
						/>
					</Field>
					<Field label="Port" forId="{id}-port" help="563 when encrypted, 119 when not.">
						<input
							id="{id}-port"
							class="input"
							type="number"
							min="1"
							max="65535"
							bind:value={d.port}
						/>
					</Field>
					<Field
						label="Connections"
						forId="{id}-conns"
						help="How many kobload opens at once. Keep one spare under your plan's limit."
					>
						<input id="{id}-conns" class="input" type="number" min="1" bind:value={d.connections} />
					</Field>
					<Field label="Username" forId="{id}-user2">
						<input id="{id}-user2" class="input" bind:value={d.username} autocomplete="off" />
					</Field>
					<Field
						label="Password"
						forId="{id}-pass2"
						help={needsPassword
							? 'The server, port or encryption changed, so the saved password is not sent there. Type it again.'
							: undefined}
					>
						<SecretInput
							id="{id}-pass2"
							bind:value={d.password}
							placeholder={editing?.has_password && !endpointChanged(d, editing) ? 'Unchanged' : ''}
						/>
					</Field>
				</FieldGrid>
				<div>
					<SettingRow label="Encrypted" help="Use TLS. Almost every provider supports it.">
						<Switch checked={d.tls} label="Encrypted" onchange={(v) => (d = withTls(d, v))} />
					</SettingRow>
					<SettingRow label="Use this account" help="Turned off, kobload leaves it alone.">
						<Switch
							checked={d.enabled}
							label="Use this account"
							onchange={(v) => (d.enabled = v)}
						/>
					</SettingRow>
				</div>
				{#if net && !entry}<p class="note">{net.note}</p>{/if}
			{/if}

			<AdvancedBlock>
				<FieldGrid>
					<Field
						label="Priority tier"
						forId="{id}-tier"
						help="Accounts on the same tier share the work, fastest first. Higher tiers are backups, only used for pieces every lower tier is missing."
					>
						<input id="{id}-tier" class="input" type="number" min="0" bind:value={d.priority} />
					</Field>
					<Field
						label="Network"
						forId="{id}-net"
						help="Accounts on the same network (backbone) share missing-piece memory, and with the same login count as one account for the connection limit."
					>
						<input id="{id}-net" class="input" bind:value={d.backbone} placeholder="Optional" />
					</Field>
					<Field
						label="Account connection limit"
						forId="{id}-cap"
						help="Total connections your plan allows this login, across every server with the same address and username. Saving over it is refused."
					>
						<input
							id="{id}-cap"
							class="input"
							type="number"
							min="1"
							bind:value={d.account_connection_cap}
							placeholder="Unknown"
						/>
					</Field>
					<Field label="Keeps posts for (days)" forId="{id}-ret">
						<input
							id="{id}-ret"
							class="input"
							type="number"
							min="1"
							bind:value={d.retention_days}
							placeholder="Optional"
						/>
					</Field>
					<Field label="Account runs out on" forId="{id}-exp" help="We warn you two weeks before.">
						<input id="{id}-exp" class="input" type="date" bind:value={d.expires_on} />
					</Field>
					<Field
						label="Data allowance (GB)"
						forId="{id}-quota"
						help="For block accounts. Empty means unlimited."
					>
						<input
							id="{id}-quota"
							class="input"
							type="number"
							min="0"
							step="any"
							bind:value={d.quota_gb}
							placeholder="Unlimited"
						/>
					</Field>
					<Field label="Internet address type" wide>
						<Segmented
							options={ipOptions}
							bind:value={d.ip_preference}
							label="Internet address type"
						/>
					</Field>
				</FieldGrid>
				<SettingRow
					label="Check the server's certificate"
					help="Turn off only for a server with a self-signed certificate."
				>
					<Switch
						checked={d.verify_cert}
						disabled={!d.tls}
						label="Check the server's certificate"
						onchange={(v) => (d.verify_cert = v)}
					/>
				</SettingRow>
			</AdvancedBlock>

			<ChecksPanel {checker} run={() => void checker.run(body)} test={testOld} />
		{/if}
	</div>
</EditorSheet>

{#if removing && editing}
	<Confirm
		title="Remove {editing.name}?"
		message="kobload stops using this account straight away. Your account with the provider is not touched."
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
	.note {
		margin: 0;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.danger {
		color: var(--err);
	}
</style>
