<script lang="ts">
	import { onMount } from 'svelte';
	import Zap from '@lucide/svelte/icons/zap';
	import { SecretInput, toasts } from '@koblibs/ui';
	import { sabImport, sabImportOffer } from '#lib/api/catalog.js';
	import type { DownloadClient } from '#lib/api/clients.js';
	import { maybe } from '#lib/api/load.js';
	import type { SabImportOffer } from '#lib/api/types.js';

	let { client, onDone }: { client: DownloadClient; onDone: () => void } = $props();

	const KEY = 'kobload.sab-import.dismissed';
	let offer = $state<SabImportOffer | null>(null);
	let open = $state(false);
	let passwords = $state<Record<string, string>>({});
	let busy = $state(false);
	let dismissed = $state(false);

	onMount(async () => {
		try {
			dismissed = localStorage.getItem(KEY) === client.id;
		} catch {
			dismissed = false;
		}
		if (dismissed) return;
		offer = (await maybe(sabImportOffer(client.id)).catch(() => undefined)) ?? null;
	});

	const fresh = $derived(offer?.servers.filter((s) => !s.already_added) ?? []);
	const where = $derived.by(() => {
		try {
			return new URL(client.base_url).host;
		} catch {
			return client.base_url;
		}
	});

	function noThanks() {
		dismissed = true;
		try {
			localStorage.setItem(KEY, client.id);
		} catch {
			/* private mode: it comes back next visit */
		}
	}

	async function copy() {
		const missing = fresh.filter((s) => !passwords[s.host]?.trim());
		if (missing.length) {
			toasts.show(`Type the password for ${missing.map((s) => s.host).join(', ')}`);
			return;
		}
		busy = true;
		try {
			const r = await sabImport(
				client.id,
				fresh.map((s) => ({ host: s.host, password: passwords[s.host] }))
			);
			toasts.show(`Copied ${r.created} ${r.created === 1 ? 'server' : 'servers'} from SABnzbd`);
			for (const e of r.errors ?? []) toasts.show(e);
			onDone();
			offer = null;
		} catch (e) {
			toasts.error("Couldn't copy them", e);
		} finally {
			busy = false;
		}
	}
</script>

{#if !dismissed && fresh.length}
	<section class="offer" aria-labelledby="sab-offer">
		<span class="icon"><Zap size={20} aria-hidden="true" /></span>
		<div class="body">
			<h3 id="sab-offer">Found SABnzbd's accounts</h3>
			<p>
				SABnzbd at {where} has {fresh.length} usenet {fresh.length === 1 ? 'server' : 'servers'} kobload
				doesn't. Copy {fresh.length === 1 ? 'it' : 'them'} in? kobload's own downloader is faster, and
				you can keep SABnzbd as a backup.
			</p>
			{#if open}
				<p class="hint">SABnzbd hides its passwords, so type each one again.</p>
				<div class="list">
					{#each fresh as s (s.host)}
						<label class="srv">
							<span>
								{s.name || s.host}
								<span class="muted">· {s.username} · {s.connections} connections</span>
							</span>
							<SecretInput
								bind:value={passwords[s.host]}
								label="Password for {s.host}"
								placeholder="Password"
							/>
						</label>
					{/each}
				</div>
			{/if}
			<div class="actions">
				{#if open}
					<button type="button" class="btn btn-quiet btn-sm" disabled={busy} onclick={copy}>
						{busy
							? 'Copying…'
							: `Copy ${fresh.length === 1 ? 'it' : fresh.length === 2 ? 'both' : 'them'}`}
					</button>
				{:else}
					<button type="button" class="btn btn-quiet btn-sm" onclick={() => (open = true)}>
						Copy {fresh.length === 1
							? 'the server'
							: fresh.length === 2
								? 'both servers'
								: `${fresh.length} servers`}
					</button>
				{/if}
				<button type="button" class="btn btn-ghost btn-sm" onclick={noThanks}>No thanks</button>
			</div>
		</div>
	</section>
{/if}

<style>
	.offer {
		display: flex;
		gap: 16px;
		padding: 20px;
		border-radius: var(--r3);
		border: 1px solid var(--line-soft);
		background: var(--elev1);
	}
	.icon {
		color: var(--acc-down);
		flex: none;
	}
	.body {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	h3 {
		margin: 0;
		font-family: var(--font);
		font-size: var(--fs-md);
	}
	p {
		margin: 0;
		color: var(--text-md);
		font-size: var(--fs-sm);
	}
	.hint {
		color: var(--text-lo);
	}
	.list {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}
	.srv {
		display: flex;
		flex-direction: column;
		gap: 6px;
		font-size: var(--fs-sm);
		font-weight: 600;
	}
	.actions {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
</style>
