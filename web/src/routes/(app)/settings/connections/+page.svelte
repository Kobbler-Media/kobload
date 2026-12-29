<script lang="ts">
	import SettingsPage from '#lib/settings/SettingsPage.svelte';
	import KobblerCard from '#lib/settings/connections/KobblerCard.svelte';
	import ApiKeysCard from '#lib/settings/connections/ApiKeysCard.svelte';
	import WebhooksCard from '#lib/settings/connections/WebhooksCard.svelte';
	import PeopleCard from '#lib/settings/connections/PeopleCard.svelte';
	import { useFind } from '#lib/settings/find.svelte.js';

	let { data } = $props();
	useFind();
</script>

<SettingsPage title="Connections" help="Apps that use kobload, and the people who can sign in.">
	<div class="grid">
		<KobblerCard row={data.kobbler} nats={data.nats} keys={data.keys} />
		<ApiKeysCard keys={data.keys} />
		<WebhooksCard hooks={data.hooks} />
		<PeopleCard users={data.users} />
	</div>
</SettingsPage>

<style>
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr));
		gap: 16px;
		align-items: start;
	}
</style>
