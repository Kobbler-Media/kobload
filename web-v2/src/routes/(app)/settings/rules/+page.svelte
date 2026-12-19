<script lang="ts">
	import SettingsPage from '#lib/settings/SettingsPage.svelte';
	import RulesCard from '#lib/settings/rules/RulesCard.svelte';
	import ProtocolCard from '#lib/settings/rules/ProtocolCard.svelte';
	import FakesCard from '#lib/settings/rules/FakesCard.svelte';
	import TimingCard from '#lib/settings/rules/TimingCard.svelte';
	import MediaTypesCard from '#lib/settings/rules/MediaTypesCard.svelte';
	import { orderSentence } from '#lib/settings/rules.js';
	import { useFind } from '#lib/settings/find.svelte.js';

	let { data } = $props();
	useFind();
</script>

<SettingsPage title="What we pick" help="Rules for choosing between releases.">
	<div class="cards">
		<RulesCard profiles={data.profiles} />
		<ProtocolCard defaults={data.protocol} />
		<FakesCard length={data.length} />
		<TimingCard upgrade={data.upgrade} />
		<MediaTypesCard
			types={data.types}
			handlers={data.handlers}
			mainOrder={orderSentence(
				data.protocol.protocol_priority,
				data.protocol.protocol_delay_minutes
			).toLowerCase()}
		/>
	</div>
</SettingsPage>

<style>
	.cards {
		display: flex;
		flex-direction: column;
		gap: 16px;
		max-width: 1000px;
	}
</style>
