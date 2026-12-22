<script lang="ts">
	import Ellipsis from '@lucide/svelte/icons/ellipsis';
	import { page } from '$app/state';
	import { ActionSheet, toasts } from '@koblibs/ui';
	import { auth } from '#lib/state/auth.svelte.js';
	import { counts } from '#lib/state/counts.svelte.js';
	import { prefs } from '#lib/state/prefs.svelte.js';
	import { activeHref, routePath } from './active.js';
	import { link } from './link.js';
	import { footNav, mainNav } from './nav.js';
	import { signOut } from './signOut.js';
	import { switchLook } from './switch.js';

	let more = $state(false);
	const path = $derived(routePath(page.route.id));
	const active = $derived(
		activeHref(
			path,
			mainNav.map((i) => i.href)
		)
	);
	const inMore = $derived(
		!active && !!activeHref(path, [...footNav.map((i) => i.href), '/account'])
	);
</script>

<nav class="tabs" aria-label="Main">
	{#each mainNav as t (t.href)}
		<a
			href={link(t.href)}
			class={{ on: active === t.href }}
			aria-current={active === t.href ? 'page' : undefined}
		>
			<t.icon size={22} strokeWidth={1.8} aria-hidden="true" />
			<span>{t.label}</span>
			{#if t.counted && counts.wanted}<span
					class="dot"
					aria-label="{counts.wanted} could use a look"
				></span>{/if}
		</a>
	{/each}
	<button
		class={{ on: inMore }}
		aria-haspopup="menu"
		aria-expanded={more}
		onclick={() => (more = true)}
	>
		<Ellipsis size={22} strokeWidth={1.8} aria-hidden="true" />
		<span>More</span>
	</button>
</nav>

{#if more}
	<ActionSheet title="More" detail={auth.email || undefined} onClose={() => (more = false)}>
		{#each footNav as i (i.href)}
			<a role="menuitem" href={link(i.href)}>{i.label}</a>
		{/each}
		<a role="menuitem" href={link('/account')}>Your account</a>
		<button
			role="menuitem"
			onclick={() => prefs.setTheme(prefs.theme === 'dark' ? 'light' : 'dark')}
		>
			{prefs.theme === 'dark' ? 'Light theme' : 'Dark theme'}
		</button>
		<button
			role="menuitem"
			onclick={() =>
				switchLook('classic').catch((e) => toasts.error("Couldn't switch to the classic look", e))}
		>
			Use classic look
		</button>
		<hr />
		<button role="menuitem" onclick={signOut}>Sign out</button>
	</ActionSheet>
{/if}

<style>
	.tabs {
		display: none;
	}
	@media (max-width: 720px) {
		.tabs {
			position: fixed;
			inset: auto 0 0 0;
			z-index: var(--z-nav);
			display: grid;
			grid-template-columns: repeat(5, 1fr);
			padding: 0 4px env(safe-area-inset-bottom, 0px);
			background: var(--elev1);
			border-top: 1px solid var(--line-soft);
		}
	}
	a,
	button {
		position: relative;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 3px;
		height: 64px;
		font-size: var(--fs-xs);
		font-weight: 600;
		color: var(--text-lo);
	}
	.on {
		color: var(--text-hi);
	}
	.dot {
		position: absolute;
		top: 10px;
		left: calc(50% + 8px);
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: var(--action);
	}
</style>
