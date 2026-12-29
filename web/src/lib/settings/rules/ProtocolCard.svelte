<script lang="ts">
	import { advanced, Segmented, SectionCard, SettingRow, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import { setProtocolDefaults, type ProtocolDefaults } from '#lib/api/defaults.js';
	import {
		DELAY_CHOICES,
		ORDER_OPTIONS,
		formatMinutes,
		orderOf,
		orderSentence,
		orderToPriority,
		type Order
	} from '../rules.js';
	import ExactMinutes from './ExactMinutes.svelte';

	let { defaults }: { defaults: ProtocolDefaults } = $props();

	let saving = $state(false);
	const order = $derived(orderOf(defaults.protocol_priority));
	const delay = $derived(defaults.protocol_delay_minutes ?? 0);
	const delays = $derived(
		DELAY_CHOICES.includes(delay) ? DELAY_CHOICES : [...DELAY_CHOICES, delay].sort((a, b) => a - b)
	);

	async function save(next: ProtocolDefaults) {
		saving = true;
		try {
			await setProtocolDefaults(next);
			await invalidateAll();
			toasts.show(orderSentence(next.protocol_priority, next.protocol_delay_minutes));
		} catch (e) {
			toasts.error("Couldn't save the order", e);
		} finally {
			saving = false;
		}
	}
</script>

<SectionCard
	id="protocol"
	title="Usenet or torrents first"
	help={orderSentence(defaults.protocol_priority, defaults.protocol_delay_minutes)}
>
	<SettingRow
		label="Look first on"
		help="Each kind can have its own order under Advanced, in Media types."
		field="protocol_priority"
	>
		<Segmented
			label="Look first on"
			options={ORDER_OPTIONS}
			value={order}
			disabled={saving}
			onchange={(v) =>
				save({
					protocol_priority: orderToPriority(v as Order),
					protocol_delay_minutes: defaults.protocol_delay_minutes
				})}
		/>
	</SettingRow>
	{#if order !== 'none'}
		<SettingRow
			label="Wait before trying the other"
			help="Gives the first choice a head start before kobload takes a release from the other."
			field="protocol_delay_minutes"
			forId="protocol-delay"
		>
			<select
				id="protocol-delay"
				class="select"
				value={String(delay)}
				disabled={saving}
				onchange={(e) =>
					save({
						protocol_priority: defaults.protocol_priority,
						protocol_delay_minutes: Number(e.currentTarget.value) || null
					})}
			>
				{#each delays as m (m)}<option value={String(m)}>
						{m ? formatMinutes(m) : "Don't wait"}
					</option>{/each}
			</select>
		</SettingRow>
		{#if advanced.on}
			<SettingRow
				label="Exact number of minutes"
				help="For a wait the list doesn't have."
				forId="protocol-minutes"
			>
				<ExactMinutes
					id="protocol-minutes"
					value={delay}
					disabled={saving}
					onset={(m) =>
						save({
							protocol_priority: defaults.protocol_priority,
							protocol_delay_minutes: m || null
						})}
				/>
			</SettingRow>
		{/if}
	{/if}
</SectionCard>
