<script lang="ts">
  import { onMount } from 'svelte';
  import { getTorrentSettings, getVpn } from '#lib/api/client.js';
  import type { TorrentSettings, Vpn } from '#lib/types.js';
  import LoadingState from '#lib/components/LoadingState.svelte';
  import TorrentSettingsCard from '#lib/components/settings/TorrentSettingsCard.svelte';
  import VpnCard from '#lib/components/settings/VpnCard.svelte';

  let settings = $state<TorrentSettings | null>(null);
  let vpn = $state<Vpn | null>(null);
  let error = $state('');

  onMount(async () => {
    try {
      [settings, vpn] = await Promise.all([getTorrentSettings(), getVpn()]);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to load torrent settings';
    }
  });
</script>

<div class="page-header">
  <div>
    <h1>Torrents and VPN</h1>
    <p class="muted">
      Public torrents play and download on kobload's own engine, through your VPN. Private ones stay
      on Transmission.
    </p>
  </div>
</div>

{#if error}
  <div class="error">{error}</div>
{:else if settings && vpn}
  <div class="cards">
    <VpnCard bind:vpn />
    <TorrentSettingsCard bind:settings />
  </div>
{:else}
  <LoadingState message="Loading torrent settings..." />
{/if}

<style>
  .page-header {
    margin-bottom: 20px;
  }

  .page-header h1 {
    margin: 0 0 6px;
    font-size: 24px;
    font-family: 'Palatino Linotype', 'Book Antiqua', Palatino, serif;
  }

  .muted {
    color: var(--muted);
    font-size: 14px;
    margin: 0;
  }

  .cards {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .error {
    padding: 12px;
    border-radius: 12px;
    font-size: 13px;
    background: rgba(220, 53, 69, 0.15);
    border: 1px solid rgba(220, 53, 69, 0.3);
    color: #dc3545;
  }
</style>
