<script lang="ts">
	import Plus from '@lucide/svelte/icons/plus';
	import { Menu } from '@koblibs/ui';

	let {
		onpick,
		quiet = false
	}: { onpick: (kind: 'usenet' | 'debrid' | 'app') => void; quiet?: boolean } = $props();
	let open = $state(false);
</script>

<div class="add">
	<button
		type="button"
		class="btn {quiet ? 'btn-quiet btn-sm' : 'btn-primary'}"
		aria-haspopup="menu"
		aria-expanded={open}
		onclick={() => (open = !open)}
	>
		<Plus size={16} aria-hidden="true" /> Add
	</button>
	<Menu {open} onClose={() => (open = false)} label="Add to how we download">
		<button type="button" role="menuitem" onclick={() => onpick('usenet')}>Usenet account</button>
		<button type="button" role="menuitem" onclick={() => onpick('debrid')}>Debrid service</button>
		<button type="button" role="menuitem" onclick={() => onpick('app')}>Download app</button>
	</Menu>
</div>

<style>
	.add {
		position: relative;
	}
</style>
