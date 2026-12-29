<script lang="ts">
	import { SectionCard, SettingRow, Switch } from '@koblibs/ui';
	import { auth } from '#lib/state/auth.svelte.js';
	import { prefs } from '#lib/state/prefs.svelte.js';
	import { signOut } from '#lib/shell/signOut.js';
</script>

<svelte:head><title>Your account · kobload</title></svelte:head>

<div class="page">
	<header class="page-head">
		<div>
			<h1>Your account</h1>
			{#if auth.email}<p class="muted">Signed in as {auth.email}</p>{/if}
		</div>
		<button class="btn btn-quiet" onclick={signOut}>Sign out</button>
	</header>

	<SectionCard id="look" title="Look and feel">
		<SettingRow label="Light theme" help="Saved to your account, so every browser follows.">
			<Switch
				label="Light theme"
				checked={prefs.theme === 'light'}
				onchange={(on) => prefs.setTheme(on ? 'light' : 'dark')}
			/>
		</SettingRow>
	</SectionCard>
</div>
