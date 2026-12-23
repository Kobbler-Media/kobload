<script lang="ts">
  import { untrack } from 'svelte';
  import { saveVpn, testVpn, type TestConnectionResult } from '#lib/api/client.js';
  import { showToast } from '#lib/stores/toast.svelte.js';
  import type { Vpn, VpnInput } from '#lib/types.js';

  let { vpn = $bindable() }: { vpn: Vpn } = $props();

  let file = $state('');
  let port = $state<number | null>(untrack(() => vpn.listen_port));
  let saving = $state(false);
  let testing = $state(false);
  let error = $state('');
  let result = $state<TestConnectionResult | null>(null);

  const installed = $derived(vpn.engine !== 'not_configured');
  const connected = $derived(vpn.configured && !!vpn.status?.connected);
  const chip = $derived.by(() => {
    if (!installed) return 'not installed';
    if (vpn.engine === 'unavailable') return 'engine not answering';
    if (!vpn.configured) return 'not set up';
    return connected ? 'connected' : 'not connected';
  });

  const save = async (change: Partial<VpnInput>, done: string) => {
    saving = true;
    error = '';
    result = null;
    try {
      const { listen_port, indexers, debrid } = vpn;
      vpn = await saveVpn({ listen_port, indexers, debrid, ...change });
      file = '';
      port = vpn.listen_port;
      showToast(done);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to save the VPN';
    } finally {
      saving = false;
    }
  };

  const remove = () => {
    if (!confirm('Remove the VPN? Public torrents stop playing and downloading on the engine.')) {
      return;
    }
    save({ wireguard: null, indexers: false, debrid: false }, 'VPN removed');
  };

  const test = async () => {
    testing = true;
    try {
      result = await testVpn();
    } catch (err) {
      result = { success: false, message: err instanceof Error ? err.message : 'Test failed' };
    } finally {
      testing = false;
    }
  };

  const pick = async (input: HTMLInputElement) => {
    file = (await input.files?.[0]?.text()) ?? file;
  };
</script>

<section class="card">
  <div class="modal-form">
    <div class="head">
      <h2>VPN</h2>
      <span class={['chip', { connected }]}>{chip}</span>
    </div>
    <p class="hint">
      {#if !installed}
        The torrent engine carries the VPN, and it is not running here. Start the kobload-torrent
        service first.
      {:else}
        Only the traffic below goes through it. Torrents on the own engine always do, and stop if it
        drops.
      {/if}
    </p>
    {#if error}<div class="error">{error}</div>{/if}

    {#if installed}
      {#if vpn.configured}
        <p class="endpoint">
          {vpn.endpoint ?? 'WireGuard'}
          {#if !connected && vpn.status?.reason}<span class="hint">{vpn.status.reason}</span>{/if}
        </p>
      {/if}

      <label>
        {vpn.configured ? 'Replace the WireGuard file' : 'WireGuard file'}
        <textarea
          rows="6"
          spellcheck="false"
          autocomplete="off"
          placeholder="[Interface]"
          bind:value={file}></textarea>
        <span class="hint">
          From your VPN provider. It holds a private key, so kobload never shows it again.
        </span>
      </label>
      <input
        type="file"
        accept=".conf,text/plain"
        aria-label="Choose a WireGuard file"
        onchange={(e) => pick(e.currentTarget)}
      />

      {#if vpn.configured}
        <div class="checkbox-row">
          <label class="checkbox">
            <input
              type="checkbox"
              checked={vpn.indexers}
              disabled={saving}
              onchange={(e) => save({ indexers: e.currentTarget.checked }, 'VPN saved')}
            />
            Indexer searches use the VPN
          </label>
          <label class="checkbox">
            <input
              type="checkbox"
              checked={vpn.debrid}
              disabled={saving}
              onchange={(e) => save({ debrid: e.currentTarget.checked }, 'VPN saved')}
            />
            Debrid uses the VPN
          </label>
        </div>
        <p class="hint">
          Some private sites object to a login from a new address, and some debrid services block
          VPN addresses.
        </p>
        <label>
          Forwarded port
          <input type="number" min="1" max="65535" placeholder="None" bind:value={port} />
          <span class="hint">Leave empty if your VPN doesn't forward one.</span>
        </label>
      {/if}

      {#if result}
        <div class={['test-result', { success: result.success }]}>{result.message}</div>
      {/if}

      <div class="actions">
        <button
          class="btn compact"
          type="button"
          disabled={saving || (!file.trim() && (port ?? null) === vpn.listen_port)}
          onclick={() =>
            save(
              { listen_port: port ?? null, ...(file.trim() ? { wireguard: file } : {}) },
              'VPN saved'
            )}
        >
          {saving ? 'Saving...' : 'Save'}
        </button>
        {#if vpn.configured}
          <button class="btn compact alt" type="button" onclick={test} disabled={testing}>
            {testing ? 'Testing...' : 'Test'}
          </button>
          <button class="btn compact alt" type="button" onclick={remove} disabled={saving}>
            Remove
          </button>
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  .card {
    background: var(--card);
    border: 1px solid var(--ring);
    border-radius: 16px;
    padding: 18px;
  }

  h2 {
    margin: 0;
    font-size: 16px;
  }

  .hint {
    margin: 0;
    font-size: 11px;
    color: var(--muted);
  }

  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .chip {
    font-size: 11px;
    padding: 4px 8px;
    border-radius: 6px;
    background: var(--tag-bg);
    color: var(--tag-text);
  }

  .chip.connected {
    background: rgba(40, 167, 69, 0.15);
    color: #28a745;
  }

  .endpoint {
    margin: 0;
    font-size: 13px;
    word-break: break-all;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
