<script lang="ts">
	import SettingsPage from '#lib/settings/SettingsPage.svelte';
	import AiMatcherCard from '#lib/settings/koblem/AiMatcherCard.svelte';

	let { data } = $props();
</script>

<SettingsPage title="AI matcher" help="koblem reads release names the usual matching can't place.">
	<div class="cards"><AiMatcherCard settings={data.settings} /></div>
</SettingsPage>

<style>
	.cards {
		max-width: 1000px;
	}
</style>
