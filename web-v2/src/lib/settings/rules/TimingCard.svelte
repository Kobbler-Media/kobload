<script lang="ts">
	import { SectionCard, SettingRow, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import { setUpgradeDefaults, type UpgradeDefaults } from '#lib/api/defaults.js';
	import { WINDOW_CHOICES, formatWindow } from '../rules.js';

	let { upgrade }: { upgrade: UpgradeDefaults } = $props();

	let saving = $state(false);
	let custom = $state('');
	const hours = $derived(upgrade.upgrade_window_hours);
	const choices = $derived(
		WINDOW_CHOICES.includes(hours)
			? WINDOW_CHOICES
			: [...WINDOW_CHOICES, hours].sort((a, b) => a - b)
	);

	async function save(h: number) {
		if (!Number.isInteger(h) || h < 0) {
			toasts.show('Hours have to be a whole number, 0 or more.');
			return;
		}
		saving = true;
		try {
			await setUpgradeDefaults({ upgrade_window_hours: h });
			await invalidateAll();
			toasts.show(
				h
					? `Keeps improving downloads for ${formatWindow(h).toLowerCase()}`
					: 'Stopped improving downloads'
			);
			custom = '';
		} catch (e) {
			toasts.error("Couldn't save the upgrade window", e);
		} finally {
			saving = false;
		}
	}
</script>

<SectionCard
	id="timing"
	title="Timing"
	help="How long and how often kobload keeps looking."
	advancedOnly
>
	<SettingRow
		label="Keep improving downloads for"
		help="After a download, kobload swaps it for a better copy if one turns up in this time. Each rule set can stop sooner with its stop-improving score."
		field="upgrade_window_hours"
		forId="upgrade-window"
	>
		<select
			id="upgrade-window"
			class="select"
			value={String(hours)}
			disabled={saving}
			onchange={(e) => save(Number(e.currentTarget.value))}
		>
			{#each choices as h (h)}<option value={String(h)}>{formatWindow(h)}</option>{/each}
		</select>
	</SettingRow>
	<SettingRow
		label="Exact number of hours"
		help="For a window the list doesn't have. 0 turns improving off."
		forId="upgrade-hours"
	>
		<input
			id="upgrade-hours"
			class="input hours"
			type="number"
			min="0"
			step="1"
			inputmode="numeric"
			placeholder={String(hours)}
			bind:value={custom}
			disabled={saving}
			onkeydown={(e) => e.key === 'Enter' && custom !== '' && save(Number(custom))}
		/>
		<button
			class="btn btn-quiet btn-sm"
			disabled={saving || custom === ''}
			onclick={() => save(Number(custom))}
		>
			Set
		</button>
	</SettingRow>
	<p class="note">
		The wait before trying the other of usenet and torrents is set above, under "Usenet or torrents
		first". How often old wants are searched again is set per want, on its page under Advanced.
	</p>
</SectionCard>

<style>
	.hours {
		width: 110px;
	}
	.note {
		margin-top: 8px;
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
</style>
