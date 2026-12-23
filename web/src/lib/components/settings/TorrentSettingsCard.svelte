<script lang="ts">
  import { untrack } from 'svelte';
  import { saveTorrentSettings } from '#lib/api/client.js';
  import { showToast } from '#lib/stores/toast.svelte.js';
  import type { StreamWith, TorrentSettings } from '#lib/types.js';

  let { settings = $bindable() }: { settings: TorrentSettings } = $props();

  const MB = 1_000_000;
  const PLAY_WITH: { value: StreamWith; label: string; hint: string }[] = [
    {
      value: 'transmission_for_private',
      label: 'Own engine, private on Transmission',
      hint: 'Private torrents play on Transmission, which their trackers know, and stay there to seed.'
    },
    {
      value: 'engine',
      label: 'Own engine only',
      hint: 'Private torrents are not offered for streaming.'
    },
    {
      value: 'transmission',
      label: 'Always Transmission',
      hint: 'Everything goes to Transmission, on its own connection. Seeking is slower, and public torrents see your address unless Transmission has a VPN of its own.'
    }
  ];

  const scaled = (value: number | null, per: number) =>
    value === null ? null : +(value / per).toFixed(2);

  const toForm = (s: TorrentSettings) => ({
    stream_with: s.stream_with,
    streaming_only: s.streaming_only,
    index_downloads: s.index_downloads,
    down: scaled(s.download_limit_bps, MB),
    up: scaled(s.upload_limit_bps, MB),
    ratio: s.seed_ratio,
    hours: scaled(s.seed_minutes, 60),
    days: s.keep_days as number | null,
    trackers: s.trackers.join('\n')
  });

  let form = $state(untrack(() => toForm(settings)));
  let saving = $state(false);
  let error = $state('');

  const choice = $derived(PLAY_WITH.find((p) => p.value === form.stream_with));
  const limit = (mb: number | null) => (mb ? Math.round(mb * MB) : null);

  const save = async () => {
    saving = true;
    error = '';
    try {
      settings = await saveTorrentSettings({
        stream_with: form.stream_with,
        streaming_only: form.streaming_only,
        index_downloads: form.index_downloads,
        download_limit_bps: limit(form.down),
        upload_limit_bps: limit(form.up),
        seed_ratio: form.ratio ?? null,
        seed_minutes: form.hours == null ? null : Math.round(form.hours * 60),
        keep_days: form.days ?? 0,
        trackers: form.trackers.split(/\s+/).filter(Boolean)
      });
      form = toForm(settings);
      showToast('Torrent settings saved');
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to save torrent settings';
    } finally {
      saving = false;
    }
  };
</script>

<section class="card">
  <form
    class="modal-form"
    onsubmit={(e) => {
      e.preventDefault();
      save();
    }}
  >
    <h2>Torrents</h2>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="form-grid">
      <label>
        Play torrents with
        <select bind:value={form.stream_with}>
          {#each PLAY_WITH as p (p.value)}<option value={p.value}>{p.label}</option>{/each}
        </select>
        <span class="hint">{choice?.hint}</span>
      </label>
      {#if form.stream_with !== 'transmission'}
        <label>
          Use the own engine for
          <select bind:value={form.streaming_only}>
            <option value={false}>Streaming and downloads</option>
            <option value={true}>Streaming only</option>
          </select>
          <span class="hint">
            {form.streaming_only
              ? 'Downloads from public sites go to Transmission.'
              : 'Downloads from public sites use the engine and the VPN too. Usenet still goes first if you set it to.'}
          </span>
        </label>
        {#if !form.streaming_only}
          <label>
            Download from the torrent index too
            <select bind:value={form.index_downloads}>
              <option value={false}>No, only from my sites</option>
              <option value={true}>Yes</option>
            </select>
            <span class="hint">
              The index is what bitmagnet and public lists have found. Only torrents with at least 3
              seeders right now are taken. Streaming and debrid use it either way.
            </span>
          </label>
        {/if}
      {/if}
      <label>
        Download limit (MB/s)
        <input type="number" min="0" step="any" placeholder="No limit" bind:value={form.down} />
      </label>
      <label>
        Upload limit (MB/s)
        <input type="number" min="0" step="any" placeholder="No limit" bind:value={form.up} />
        <span class="hint">Peers send more to those who share, so leave some.</span>
      </label>
      <label>
        Seed until this ratio
        <input type="number" min="0" step="any" placeholder="No limit" bind:value={form.ratio} />
        <span class="hint">
          Or for the hours set here, whichever comes first. Public torrents only.
        </span>
      </label>
      <label>
        Seed for at most (hours)
        <input type="number" min="0" step="any" placeholder="No limit" bind:value={form.hours} />
      </label>
      <label>
        Keep streamed torrents (days)
        <input type="number" min="1" step="1" required bind:value={form.days} />
        <span class="hint">Counted from when they were last played.</span>
      </label>
    </div>
    <label>
      Extra trackers
      <textarea rows="6" bind:value={form.trackers}></textarea>
      <span class="hint">
        One per line. Asked about every public torrent, and for how many people share it.
      </span>
    </label>
    <div>
      <button class="btn compact" type="submit" disabled={saving}>
        {saving ? 'Saving...' : 'Save'}
      </button>
    </div>
  </form>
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
</style>
