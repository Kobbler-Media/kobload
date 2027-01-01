<script lang="ts">
	import { untrack } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import {
		advanced,
		CheckList,
		Confirm,
		SectionCard,
		SettingRow,
		Switch,
		toasts,
		type Check
	} from '@koblibs/ui';
	import { saveVpn, testVpn, type Vpn, type VpnInput } from '#lib/api/torrents.js';
	import { pill } from '#lib/ui/tone.js';
	import ItemRow from '../ItemRow.svelte';
	import { testTicks } from './checks.js';
	import { vpnPill, vpnSub } from './torrents.js';

	let { vpn }: { vpn: Vpn } = $props();

	let pasting = $state(false);
	let file = $state('');
	let port = $state(untrack(() => vpn.listen_port?.toString() ?? ''));
	let removing = $state(false);
	let saving = $state(false);
	let result = $state<Check[] | null>(null);
	const usable = $derived(vpn.engine !== 'not_configured');
	const portChanged = $derived(String(port ?? '') !== (vpn.listen_port?.toString() ?? ''));
	const id = $props.id();

	async function save(change: Partial<VpnInput>, done: string) {
		saving = true;
		try {
			const { listen_port, indexers, debrid } = vpn;
			await saveVpn({ listen_port, indexers, debrid, ...change });
			toasts.show(done);
			pasting = false;
			file = '';
			result = null;
			await refreshAll();
		} catch (e) {
			toasts.error("Couldn't save the VPN", e);
		} finally {
			saving = false;
		}
	}

	async function test() {
		result = [{ state: 'pending', title: 'Testing…' }];
		try {
			result = testTicks(await testVpn(), 'Connected');
		} catch (e) {
			result = testTicks({ success: false, message: e instanceof Error ? e.message : '' });
		}
	}

	async function pick(e: Event & { currentTarget: HTMLInputElement }) {
		file = (await e.currentTarget.files?.[0]?.text()) ?? file;
	}
</script>

<SectionCard
	id="vpn"
	title="VPN"
	help="Only the traffic you choose goes through it. Nothing else on this server changes."
>
	<ItemRow title="WireGuard" sub={vpnSub(vpn)} pill={pill(vpnPill(vpn))}>
		{#if vpn.configured && usable}
			<button type="button" class="btn btn-ghost btn-sm" onclick={test}>Test</button>
		{/if}
		<button
			type="button"
			class="btn btn-quiet btn-sm"
			disabled={!usable}
			onclick={() => (pasting = !pasting)}
		>
			{vpn.configured ? 'Replace' : 'Add'}
		</button>
	</ItemRow>
	{#if result}<CheckList items={result} label="VPN test" />{/if}
	{#if pasting}
		<div class="paste">
			<label for="{id}-file">
				Paste the WireGuard file from your VPN provider, or choose it below. It holds a private key,
				so kobload never shows it again.
			</label>
			<textarea
				id="{id}-file"
				class="input"
				rows="9"
				spellcheck="false"
				autocomplete="off"
				placeholder="[Interface]"
				bind:value={file}></textarea>
			<div class="ends">
				<input type="file" accept=".conf,text/plain" aria-label="WireGuard file" onchange={pick} />
				{#if vpn.configured}
					<button
						type="button"
						class="btn btn-quiet"
						disabled={saving}
						onclick={() => (removing = true)}
					>
						Remove VPN
					</button>
				{/if}
				<button
					type="button"
					class="btn btn-primary"
					disabled={saving || !file.trim()}
					onclick={() => save({ wireguard: file }, 'Saved the VPN')}
				>
					Save
				</button>
			</div>
		</div>
	{/if}
	{#if vpn.configured && usable}
		<SettingRow
			label="Torrents on the built-in engine"
			help="Always through the VPN, except for private sites you set to skip it. If it drops, the rest stop until it is back."
		>
			<Switch checked label="Torrents through the VPN" disabled onchange={() => {}} />
		</SettingRow>
		<SettingRow
			label="Searching sites"
			help="Some private sites object to a login from a new address."
		>
			<Switch
				checked={vpn.indexers}
				label="Search sites through the VPN"
				disabled={saving}
				onchange={(v) =>
					save({ indexers: v }, v ? 'Searches go through the VPN' : 'Searches go direct')}
			/>
		</SettingRow>
		<SettingRow label="Debrid services" help="Some services block or limit VPN addresses.">
			<Switch
				checked={vpn.debrid}
				label="Debrid through the VPN"
				disabled={saving}
				onchange={(v) =>
					save({ debrid: v }, v ? 'Debrid goes through the VPN' : 'Debrid goes direct')}
			/>
		</SettingRow>
		{#if advanced.on}
			<SettingRow
				label="Forwarded port"
				help="If your VPN forwards one, more people can connect to you. Leave empty if it doesn't."
				forId="{id}-port"
			>
				<input
					id="{id}-port"
					class="input port"
					type="number"
					min="1"
					max="65535"
					placeholder="None"
					bind:value={port}
				/>
				<button
					type="button"
					class="btn btn-quiet btn-sm"
					disabled={saving || !portChanged}
					onclick={() => save({ listen_port: port ? Number(port) : null }, 'Saved the port')}
				>
					Set
				</button>
			</SettingRow>
		{/if}
	{/if}
</SectionCard>

{#if removing}
	<Confirm
		title="Remove the VPN?"
		message="Public torrents stop playing until you add one again. You need the WireGuard file to put it back."
		confirmLabel="Remove"
		onConfirm={async () => {
			await save(
				{ wireguard: null, indexers: false, debrid: false },
				'Removed the VPN. Public torrents stop playing.'
			);
			removing = false;
		}}
		onCancel={() => (removing = false)}
	/>
{/if}

<style>
	.paste {
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 12px 0;
	}
	.paste label {
		color: var(--text-md);
		font-size: var(--fs-sm);
	}
	.paste textarea {
		height: auto;
		padding-block: 8px;
		font-family: var(--mono, monospace);
		font-size: var(--fs-sm);
	}
	.ends {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 10px;
	}
	.ends input {
		flex: 1 1 200px;
		min-width: 0;
	}
	.port {
		width: 110px;
	}
</style>
