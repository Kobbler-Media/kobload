<script lang="ts">
	let {
		id,
		value,
		disabled = false,
		onset
	}: {
		id: string;
		/** The minutes in use now. */
		value: number;
		disabled?: boolean;
		onset: (minutes: number) => void;
	} = $props();

	let typed = $state<number | null>(null);
	const valid = $derived(typed !== null && Number.isInteger(typed) && typed >= 0);

	function set() {
		if (typed === null || !valid) return;
		onset(typed);
		typed = null;
	}
</script>

<input
	{id}
	class="input"
	type="number"
	min="0"
	step="1"
	inputmode="numeric"
	placeholder={String(value)}
	bind:value={typed}
	{disabled}
	onkeydown={(e) => {
		if (e.key !== 'Enter') return;
		e.preventDefault();
		set();
	}}
/>
<button type="button" class="btn btn-quiet btn-sm" disabled={disabled || !valid} onclick={set}>
	Set
</button>

<style>
	input {
		width: 110px;
	}
</style>
