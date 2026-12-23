<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { page } from '$app/state';
	import {
		CheckList,
		Confirm,
		EmptyState,
		SectionCard,
		UsageMeter,
		formatBytes,
		toasts,
		type Check
	} from '@koblibs/ui';
	import {
		deleteClient,
		testClientById,
		updateClient,
		type DownloadClient
	} from '#lib/api/clients.js';
	import {
		deleteDebridProvider,
		setupPublicTrackers,
		testDebridById,
		updateDebridProvider,
		type DebridProvider
	} from '#lib/api/debrid.js';
	import {
		deleteUsenetServer,
		testUsenetServerById,
		updateUsenetServer,
		type UsenetServer
	} from '#lib/api/usenet.js';
	import { currentPath } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';
	import ItemRow from '../ItemRow.svelte';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import SettingsPage from '../SettingsPage.svelte';
	import AddDownloaderMenu from './AddDownloaderMenu.svelte';
	import { testTicks } from './checks.js';
	import { clientPill, clientSub } from './client.js';
	import ClientSheet from './ClientSheet.svelte';
	import { debridPill, debridSub, debridTicks } from './debrid.js';
	import DebridSheet from './DebridSheet.svelte';
	import HashIndex from './HashIndex.svelte';
	import type { DownloadersData } from './load.js';
	import SabImport from './SabImport.svelte';
	import TorrentsCard from './TorrentsCard.svelte';
	import {
		failingHost,
		usenetDraft,
		usenetPayload,
		usenetPill,
		usenetSub,
		usenetUsage
	} from './usenet.js';
	import UsenetSheet from './UsenetSheet.svelte';
	import VpnCard from './VpnCard.svelte';

	let { data }: { data: DownloadersData } = $props();

	type Open =
		| { kind: 'usenet'; item: UsenetServer | null }
		| { kind: 'debrid'; item: DebridProvider | null }
		| { kind: 'app'; item: DownloadClient | null };
	let open = $state<Open | null>(null);
	let removing = $state<{ name: string; message: string; run: () => Promise<void> } | null>(null);
	let results = $state<Record<string, Check[]>>({});
	let trackers = $state<{ created: number; skipped: number; details: string[] } | null>(null);

	const servers = $derived(
		[...data.servers].sort((a, b) => a.priority - b.priority || a.name.localeCompare(b.name))
	);
	const failing = $derived(failingHost(data.status));
	const sab = $derived(data.clients.filter((c) => c.client_type === 'sabnzbd'));
	const sabRunning = $derived(sab.some((c) => c.enabled));

	/* ?id=<id> and ?add=<kind> come from the hub; only a URL change opens a sheet, not a reload. */
	$effect(() => {
		const q = page.url.searchParams;
		const add = q.get('add');
		const edit = q.get('id');
		untrack(() => {
			if (add === 'usenet' || add === 'debrid' || add === 'app') open = { kind: add, item: null };
			else if (edit) {
				const s = data.servers.find((x) => x.id === edit);
				const p = data.debrid.find((x) => x.id === edit);
				const c = data.clients.find((x) => x.id === edit);
				open = s
					? { kind: 'usenet', item: s }
					: p
						? { kind: 'debrid', item: p }
						: c
							? { kind: 'app', item: c }
							: null;
			}
		});
	});

	async function close() {
		open = null;
		if (page.url.search) await goto(currentPath(), { replace: true, reset: false });
	}

	async function saved() {
		await close();
		await refreshAll();
	}

	async function test(id: string, fn: () => Promise<Check[]>) {
		results = { ...results, [id]: [{ state: 'pending', title: 'Testing…' }] };
		try {
			results = { ...results, [id]: await fn() };
		} catch (e) {
			results = {
				...results,
				[id]: [
					{
						state: 'err',
						title: "That didn't work",
						body: e instanceof Error ? e.message : undefined
					}
				]
			};
		}
	}

	async function act(label: string, fn: () => Promise<unknown>, done: string) {
		try {
			await fn();
			toasts.show(done);
			await refreshAll();
		} catch (e) {
			toasts.error(`${label} failed`, e);
		}
	}

	async function setupTrackers() {
		try {
			trackers = await setupPublicTrackers();
			await refreshAll();
		} catch (e) {
			toasts.error("Couldn't add the public torrent sites", e);
		}
	}

	const confirmRemove = (name: string, message: string, run: () => Promise<void>) =>
		(removing = { name, message, run });
</script>

<SettingsPage title="How we download" help="Usenet accounts, debrid services and download apps.">
	<div class="tools">
		<AddDownloaderMenu onpick={(kind) => (open = { kind, item: null })} />
	</div>

	<div class="cards">
		{#each sab as c (c.id)}<SabImport client={c} onDone={() => void refreshAll()} />{/each}

		<SectionCard
			id="usenet"
			title="Usenet accounts"
			help="The built-in engine downloads and streams from these."
		>
			{#snippet actions()}<button
					type="button"
					class="btn btn-quiet btn-sm"
					onclick={() => (open = { kind: 'usenet', item: null })}
				>
					Add
				</button>{/snippet}
			{#if sabRunning}
				<p class="note">
					SABnzbd keeps its own connections to the same accounts while it runs, so the engine's
					connections plus SABnzbd's must stay within each account's limit.
				</p>
			{/if}
			{#if !servers.length}<EmptyState
					title="No usenet accounts"
					detail="Add one and the built-in engine can download and stream from it."
				/>{/if}
			{#each servers as s (s.id)}
				{const usage = $derived(usenetUsage(s, data.usage))}
				<ItemRow
					title={s.name}
					sub={[usenetSub(s, servers), usage?.line].filter(Boolean).join(' · ')}
					pill={pill(usenetPill(s, failing))}
					dim={!s.enabled}
					onopen={() => (open = { kind: 'usenet', item: s })}
				>
					{#if usage?.allowance}
						<span class="usage">
							<UsageMeter
								used={usage.allowance.used}
								max={usage.allowance.max}
								label="{s.name}: allowance used"
								format={formatBytes}
							/>
						</span>
					{/if}
					<MoreMenu label="More for {s.name}">
						<button
							type="button"
							role="menuitem"
							onclick={() => (open = { kind: 'usenet', item: s })}
						>
							Edit
						</button>
						<button
							type="button"
							role="menuitem"
							onclick={() =>
								test(s.id, async () => testTicks(await testUsenetServerById(s.id), 'Signed in'))}
						>
							Test
						</button>
						<button
							type="button"
							role="menuitem"
							onclick={() =>
								act(
									'Saving',
									() =>
										updateUsenetServer(s.id, {
											...usenetPayload(usenetDraft(s)),
											enabled: !s.enabled
										}),
									`${s.name} is ${s.enabled ? 'off' : 'on'}`
								)}
						>
							{s.enabled ? 'Turn off' : 'Turn on'}
						</button>
						<hr />
						<button
							type="button"
							role="menuitem"
							class="danger"
							onclick={() =>
								confirmRemove(
									s.name,
									'kobload stops using this account straight away. Your account with the provider is not touched.',
									async () => {
										await deleteUsenetServer(s.id);
									}
								)}
						>
							Remove…
						</button>
					</MoreMenu>
				</ItemRow>
				{#if results[s.id]}<div class="result">
						<CheckList items={results[s.id]} label="Test for {s.name}" />
					</div>{/if}
			{/each}
		</SectionCard>

		<SectionCard
			id="debrid"
			title="Debrid"
			help="Services that already hold torrents and play them straight away."
		>
			{#snippet actions()}
				<button type="button" class="btn btn-quiet btn-sm" onclick={setupTrackers}>
					Add public torrent sites
				</button>
				<button
					type="button"
					class="btn btn-quiet btn-sm"
					onclick={() => (open = { kind: 'debrid', item: null })}
				>
					Add
				</button>
			{/snippet}
			{#if trackers}
				<div class="box" role="status">
					<p>
						Added {trackers.created} public torrent sites for streaming; {trackers.skipped} were already
						there.
					</p>
					{#if trackers.details.length}<ul>
							{#each trackers.details as line (line)}<li>{line}</li>{/each}
						</ul>{/if}
					<button type="button" class="btn btn-ghost btn-sm" onclick={() => (trackers = null)}>
						Dismiss
					</button>
				</div>
			{/if}
			{#if !data.debrid.length}<EmptyState
					title="No debrid service"
					detail="Real-Debrid and friends let Kobbler play torrents without waiting for a download."
				/>{/if}
			{#each data.debrid as p (p.id)}
				<ItemRow
					title={p.name}
					sub={debridSub(p)}
					pill={pill(debridPill(p))}
					dim={!p.enabled}
					onopen={() => (open = { kind: 'debrid', item: p })}
				>
					<MoreMenu label="More for {p.name}">
						<button
							type="button"
							role="menuitem"
							onclick={() => (open = { kind: 'debrid', item: p })}
						>
							Edit
						</button>
						<button
							type="button"
							role="menuitem"
							onclick={() => test(p.id, async () => debridTicks(await testDebridById(p.id)))}
						>
							Test
						</button>
						<button
							type="button"
							role="menuitem"
							onclick={() =>
								act(
									'Saving',
									() => updateDebridProvider(p.id, { enabled: !p.enabled }),
									`${p.name} is ${p.enabled ? 'off' : 'on'}`
								)}
						>
							{p.enabled ? 'Turn off' : 'Turn on'}
						</button>
						<hr />
						<button
							type="button"
							role="menuitem"
							class="danger"
							onclick={() =>
								confirmRemove(
									p.name,
									'Streams and downloads stop using it. Your account with the service is not touched.',
									async () => {
										await deleteDebridProvider(p.id);
									}
								)}
						>
							Remove…
						</button>
					</MoreMenu>
				</ItemRow>
				{#if results[p.id]}<div class="result">
						<CheckList items={results[p.id]} label="Test for {p.name}" />
					</div>{/if}
			{/each}
		</SectionCard>

		<SectionCard
			id="apps"
			title="Download apps"
			help="What fetches the files once kobload has picked a release."
		>
			{#snippet actions()}<button
					type="button"
					class="btn btn-quiet btn-sm"
					onclick={() => (open = { kind: 'app', item: null })}
				>
					Add
				</button>{/snippet}
			{#if !data.clients.length}<EmptyState
					title="No download apps"
					detail="Add the built-in usenet engine, Transmission or SABnzbd."
				/>{/if}
			{#each data.clients as c (c.id)}
				<ItemRow
					title={c.name}
					sub={clientSub(c, data.clientTypes)}
					pill={pill(clientPill(c))}
					dim={!c.enabled}
					onopen={() => (open = { kind: 'app', item: c })}
				>
					<MoreMenu label="More for {c.name}">
						<button type="button" role="menuitem" onclick={() => (open = { kind: 'app', item: c })}>
							Edit
						</button>
						<button
							type="button"
							role="menuitem"
							onclick={() =>
								test(c.id, async () => testTicks(await testClientById(c.id), 'It answered'))}
						>
							Test
						</button>
						{#if !c.is_default}
							<button
								type="button"
								role="menuitem"
								onclick={() =>
									act(
										'Saving',
										() => updateClient(c.id, { is_default: true }),
										`${c.name} is the default for ${c.protocol}`
									)}
							>
								Make default for {c.protocol}
							</button>
						{/if}
						<button
							type="button"
							role="menuitem"
							onclick={() =>
								act(
									'Saving',
									() => updateClient(c.id, { enabled: !c.enabled }),
									`${c.name} is ${c.enabled ? 'off' : 'on'}`
								)}
						>
							{c.enabled ? 'Turn off' : 'Turn on'}
						</button>
						<hr />
						<button
							type="button"
							role="menuitem"
							class="danger"
							onclick={() =>
								confirmRemove(
									c.name,
									"kobload stops sending downloads to it. What's already in the app stays there.",
									async () => {
										await deleteClient(c.id);
									}
								)}
						>
							Remove…
						</button>
					</MoreMenu>
				</ItemRow>
				{#if results[c.id]}<div class="result">
						<CheckList items={results[c.id]} label="Test for {c.name}" />
					</div>{/if}
			{/each}
		</SectionCard>

		{#if data.torrents}<TorrentsCard settings={data.torrents} />{/if}
		{#if data.vpn}<VpnCard vpn={data.vpn} />{/if}

		<HashIndex />
	</div>
</SettingsPage>

{#if open?.kind === 'usenet'}
	<UsenetSheet server={open.item} servers={data.servers} onClose={close} onSaved={saved} />
{:else if open?.kind === 'debrid'}
	<DebridSheet provider={open.item} onClose={close} onSaved={saved} />
{:else if open?.kind === 'app'}
	<ClientSheet client={open.item} clients={data.clients} onClose={close} onSaved={saved} />
{/if}

{#if removing}
	{const r = $derived(removing)}
	<Confirm
		title="Remove {r.name}?"
		message={r.message}
		confirmLabel="Remove"
		onConfirm={async () => {
			await r.run();
			removing = null;
			toasts.show(`Removed ${r.name}`);
			await refreshAll();
		}}
		onCancel={() => (removing = null)}
	/>
{/if}

<style>
	.tools {
		display: flex;
		justify-content: flex-end;
		margin-bottom: 16px;
	}
	.cards {
		display: flex;
		flex-direction: column;
		gap: 16px;
	}
	.note {
		margin: 0 0 8px;
		padding: 10px 14px;
		border-radius: var(--r2);
		background: var(--elev2);
		color: var(--text-md);
		font-size: var(--fs-sm);
	}
	.box {
		margin-bottom: 8px;
		padding: 12px 14px;
		border-radius: var(--r2);
		background: var(--elev2);
		font-size: var(--fs-sm);
	}
	.box p {
		margin: 0;
	}
	.box ul {
		margin: 8px 0;
		padding-left: 20px;
		color: var(--text-md);
	}
	.result {
		padding: 0 0 12px;
	}
</style>
