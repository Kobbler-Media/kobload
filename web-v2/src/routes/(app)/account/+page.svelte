<script lang="ts">
	import { SectionCard, SettingRow, Switch, toasts } from '@koblibs/ui';
	import { auth } from '#lib/state/auth.svelte.js';
	import { prefs } from '#lib/state/prefs.svelte.js';
	import { signOut } from '#lib/shell/signOut.js';
	import { switchLook } from '#lib/shell/switch.js';

	let switching = $state(false);

	async function classic() {
		switching = true;
		try {
			await switchLook('classic');
		} catch (e) {
			switching = false;
			toasts.error("Couldn't switch to the classic look", e);
		}
	}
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
		<SettingRow
			label="Light theme"
			help="Saved to your account when the server supports it, so every browser follows."
		>
			<Switch
				label="Light theme"
				checked={prefs.theme === 'light'}
				onchange={(on) => prefs.setTheme(on ? 'light' : 'dark')}
			/>
		</SettingRow>
		<SettingRow
			label="The new look"
			help="You're using it. The classic look has everything too, if you need something from it."
		>
			<button class="btn btn-quiet btn-sm" disabled={switching} onclick={classic}>
				Use classic look
			</button>
		</SettingRow>
	</SectionCard>
</div>
