<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Menu } from '@koblibs/ui';
	import Ellipsis from '@lucide/svelte/icons/ellipsis';

	let {
		label,
		ringed = false,
		children
	}: { label: string; ringed?: boolean; children: Snippet<[() => void]> } = $props();
	let open = $state(false);
	const close = () => (open = false);
</script>

<div class="more">
	<button
		type="button"
		class={['icon-btn', { ringed }]}
		aria-label={label}
		aria-haspopup="menu"
		aria-expanded={open}
		onclick={() => (open = !open)}
	>
		<Ellipsis size={20} aria-hidden="true" />
	</button>
	<Menu {open} onClose={close} {label}>
		{@render children(close)}
	</Menu>
</div>

<style>
	.more {
		position: relative;
		flex: none;
	}
</style>
