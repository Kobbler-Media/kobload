<script lang="ts">
	import { onMount } from 'svelte';
	import FindSheet from '#lib/find/FindSheet.svelte';
	import Sidebar from '#lib/shell/Sidebar.svelte';
	import TabBar from '#lib/shell/TabBar.svelte';
	import TopBar from '#lib/shell/TopBar.svelte';
	import { counts } from '#lib/state/counts.svelte.js';
	import { liveUpdates } from '#lib/state/events.svelte.js';
	import { live } from '#lib/state/live.svelte.js';
	import { ui } from '#lib/state/ui.svelte.js';

	let { children } = $props();

	onMount(() => {
		const stops = [live.start(), counts.start()];
		return () => stops.forEach((stop) => stop());
	});

	function onKeydown(e: KeyboardEvent) {
		if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
			e.preventDefault();
			ui.openFind();
		}
	}
</script>

<svelte:window onkeydown={onKeydown} />

<a class="skip sr-only" href="#main">Skip to content</a>

<Sidebar />

<div class="frame">
	<TopBar />
	{#if liveUpdates.down}
		<div class="banner" role="status">Live updates paused, reconnecting.</div>
	{/if}
	<main id="main">
		{@render children()}
	</main>
</div>

<TabBar />
<FindSheet />

<style>
	.frame {
		margin-left: var(--sidebar-w);
		min-height: 100dvh;
		display: flex;
		flex-direction: column;
	}
	main {
		width: 100%;
		max-width: 1680px;
		margin-inline: auto;
	}
	main > :global(.page) {
		padding-top: 32px;
	}
	.banner {
		position: fixed;
		top: calc(var(--topbar-h) + 8px);
		left: 50%;
		transform: translateX(-50%);
		z-index: var(--z-topbar);
		padding: 8px 16px;
		border-radius: var(--pill);
		background: var(--elev2);
		border: 1px solid var(--line);
		font-size: var(--fs-sm);
	}
	.skip:focus {
		position: fixed;
		top: 8px;
		left: 8px;
		width: auto;
		height: auto;
		clip: auto;
		z-index: 100;
		padding: 8px 12px;
		background: var(--action);
		color: var(--on-action);
		border-radius: var(--r2);
	}
	@media (max-width: 1100px) {
		.frame {
			margin-left: var(--sidebar-w-collapsed);
		}
	}
	@media (max-width: 720px) {
		.frame {
			margin-left: 0;
			padding-bottom: calc(64px + env(safe-area-inset-bottom, 0px));
		}
		main > :global(.page) {
			padding: 20px 16px 28px;
		}
	}
</style>
