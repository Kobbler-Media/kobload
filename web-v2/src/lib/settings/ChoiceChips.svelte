<script lang="ts">
	import { ChipSelect } from '@koblibs/ui';
	import { withValues, type Option } from './rules.js';

	let {
		label,
		options,
		value = $bindable([]),
		addLabel = 'Add another'
	}: { label: string; options: Option[]; value: string[]; addLabel?: string } = $props();

	let extra = $state<string[]>([]);
	let draft = $state('');
	const all = $derived(withValues(withValues(options, value), extra));

	function add(e: Event) {
		e.preventDefault();
		const v = draft.trim();
		if (!v) return;
		if (!value.includes(v)) value = [...value, v];
		if (!all.some((o) => o.value === v)) extra = [...extra, v];
		draft = '';
	}
</script>

<div class="choice">
	<ChipSelect {label} options={all} bind:value />
	<input
		class="input add"
		aria-label="{addLabel}: {label}"
		placeholder="{addLabel}…"
		bind:value={draft}
		onkeydown={(e) => e.key === 'Enter' && add(e)}
		onblur={add}
	/>
</div>

<style>
	.choice {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 8px;
	}
	.add {
		width: 150px;
		height: 32px;
		font-size: var(--fs-sm);
	}
</style>
