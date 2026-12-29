<script lang="ts">
	import Search from '@lucide/svelte/icons/search';
	import { ui } from '#lib/state/ui.svelte.js';
	import AccountMenu from './AccountMenu.svelte';
	import BrandMark from './BrandMark.svelte';
	import { link } from './link.js';
	import SpeedPill from './SpeedPill.svelte';

	const mac = typeof navigator !== 'undefined' && /Mac|iPhone|iPad/.test(navigator.platform);
</script>

<header class="topbar">
	<a class="mobile-brand" href={link('/')} aria-label="kobload home">
		<BrandMark size={26} /> kobload
	</a>
	<button class="search" onclick={() => ui.openFind()} aria-label="Find a release">
		<Search size={18} aria-hidden="true" />
		<span class="ph">Find a release</span>
		<kbd>{mac ? '⌘' : 'Ctrl'} K</kbd>
	</button>
	<div class="right">
		<SpeedPill />
		<div class="account"><AccountMenu /></div>
	</div>
</header>

<style>
	.topbar {
		position: sticky;
		top: 0;
		z-index: var(--z-topbar);
		display: flex;
		align-items: center;
		gap: 12px;
		height: var(--topbar-h);
		padding: 0 clamp(16px, 3vw, 40px);
		padding-top: env(safe-area-inset-top, 0px);
		background: var(--bg);
		border-bottom: 1px solid var(--line-soft);
	}
	.search {
		flex: 1;
		max-width: 520px;
		height: 44px;
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 0 8px 0 16px;
		border-radius: var(--pill);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		color: var(--text-lo);
		text-align: left;
	}
	.search:hover {
		border-color: var(--line);
	}
	.ph {
		flex: 1;
	}
	kbd {
		font-family: inherit;
		font-size: var(--fs-xs);
		padding: 1px 6px;
		border-radius: 6px;
		border: 1px solid var(--line);
	}
	.right {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 12px;
	}
	.mobile-brand {
		display: none;
		align-items: center;
		gap: 8px;
		font-family: var(--font-display);
		font-weight: 700;
		font-size: 18px;
	}
	@media (max-width: 720px) {
		.topbar {
			height: 56px;
		}
		.mobile-brand {
			display: flex;
		}
		.search {
			order: 3;
			flex: none;
			width: var(--hit);
			padding: 0;
			justify-content: center;
		}
		.ph,
		kbd,
		.account {
			display: none;
		}
	}
</style>
