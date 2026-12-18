<script lang="ts">
  import { getUIState, setTheme } from '#lib/stores/ui.svelte.js';
  import { savePreferences, switchLook } from '#lib/look.js';

  const ui = getUIState();
  let switching = $state(false);

  function chooseTheme(theme: 'dark' | 'light') {
    setTheme(theme);
    void savePreferences({ theme });
  }

  async function tryNewLook() {
    switching = true;
    await switchLook('v2');
  }
</script>

<div class="page-header">
  <div>
    <h1>Look and Feel</h1>
    <p class="muted">How kobload looks for you. Saved to your account, so every browser follows.</p>
  </div>
</div>

<section class="card">
  <h2>Try the new look</h2>
  <p class="muted">
    A simpler kobload: one home page that says what's going on, plain-language history for every
    download, and settings that fill themselves in. You can come back here any time from its account
    menu.
  </p>
  <button class="btn" type="button" disabled={switching} onclick={tryNewLook}>
    {switching ? 'Switching...' : 'Use the new look'}
  </button>
</section>

<section class="card">
  <h2>Theme</h2>
  <div class="choices" role="radiogroup" aria-label="Theme">
    {#each ['dark', 'light'] as const as theme (theme)}
      <button
        type="button"
        role="radio"
        aria-checked={ui.theme === theme}
        class="choice"
        class:on={ui.theme === theme}
        onclick={() => chooseTheme(theme)}
      >
        {theme === 'dark' ? 'Dark' : 'Light'}
      </button>
    {/each}
  </div>
</section>

<style>
  .page-header {
    margin-bottom: 20px;
  }

  .page-header h1 {
    margin: 0 0 6px;
    font-size: 24px;
    font-family: 'Palatino Linotype', 'Book Antiqua', Palatino, serif;
  }

  h2 {
    margin: 0 0 8px;
    font-size: 16px;
  }

  .muted {
    color: var(--muted);
    font-size: 14px;
    margin: 0 0 14px;
  }

  .card {
    background: var(--card);
    border: 1px solid var(--ring);
    border-radius: 16px;
    padding: 18px;
    margin-bottom: 16px;
    max-width: 720px;
  }

  .btn {
    padding: 10px 18px;
    border-radius: 999px;
    border: none;
    background: var(--accent);
    color: #1a1407;
    font-weight: 600;
    cursor: pointer;
  }

  .btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .choices {
    display: flex;
    gap: 8px;
  }

  .choice {
    min-width: 96px;
    padding: 10px 16px;
    border-radius: 999px;
    border: 1px solid var(--ring);
    background: transparent;
    color: var(--ink);
    cursor: pointer;
  }

  .choice.on {
    border-color: var(--accent);
    color: var(--accent);
  }
</style>
