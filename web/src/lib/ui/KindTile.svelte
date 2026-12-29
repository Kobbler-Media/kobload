<script lang="ts">
	import { IconTile } from '@koblibs/ui';
	import BookOpen from '@lucide/svelte/icons/book-open';
	import File from '@lucide/svelte/icons/file';
	import Film from '@lucide/svelte/icons/film';
	import Gamepad from '@lucide/svelte/icons/gamepad-2';
	import Headphones from '@lucide/svelte/icons/headphones';
	import Monitor from '@lucide/svelte/icons/monitor';
	import Music from '@lucide/svelte/icons/music';
	import Package from '@lucide/svelte/icons/package';
	import Trophy from '@lucide/svelte/icons/trophy';
	import type { Kind } from '#lib/api/types.js';
	import { KIND_ACCENT, KIND_LABEL } from './kind.js';

	let {
		kind = 'other',
		size = 'md',
		label,
		dim = false
	}: { kind?: Kind; size?: 'sm' | 'md' | 'lg'; label?: string; dim?: boolean } = $props();

	const ICONS = {
		movie: Film,
		tv: Monitor,
		sport: Trophy,
		book: BookOpen,
		audiobook: Headphones,
		music: Music,
		game: Gamepad,
		software: Package,
		other: File
	};
	const Icon = $derived(ICONS[kind] ?? File);
</script>

<span class={['tile', { dim }]}>
	<IconTile accent={KIND_ACCENT[kind]} {size} label={label ?? KIND_LABEL[kind] ?? KIND_LABEL.other}>
		<Icon />
	</IconTile>
</span>

<style>
	.tile {
		display: inline-flex;
		flex: none;
	}
	.dim {
		opacity: 0.5;
	}
</style>
