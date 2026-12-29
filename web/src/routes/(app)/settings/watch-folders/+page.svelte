<script lang="ts">
	import SettingsPage from '#lib/settings/SettingsPage.svelte';
	import FoldersCard from '#lib/settings/folders/FoldersCard.svelte';

	let { data } = $props();
</script>

<SettingsPage
	title="Watch folders"
	help="Files you drop in these folders are sent on, like a download."
>
	<div class="cards"><FoldersCard folders={data.folders} /></div>
</SettingsPage>

<style>
	.cards {
		max-width: 1000px;
	}
</style>
