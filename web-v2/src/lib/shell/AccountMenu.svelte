<script lang="ts">
	import LayoutTemplate from '@lucide/svelte/icons/layout-template';
	import LogOut from '@lucide/svelte/icons/log-out';
	import Moon from '@lucide/svelte/icons/moon';
	import Sun from '@lucide/svelte/icons/sun';
	import UserRound from '@lucide/svelte/icons/user-round';
	import { Avatar, Menu, toasts } from '@koblibs/ui';
	import { auth } from '#lib/state/auth.svelte.js';
	import { prefs } from '#lib/state/prefs.svelte.js';
	import { link } from './link.js';
	import { signOut } from './signOut.js';
	import { switchLook } from './switch.js';

	let open = $state(false);
	const name = $derived(auth.email || 'kobload');

	function classic() {
		switchLook('classic').catch((e) => toasts.error("Couldn't switch to the classic look", e));
	}
</script>

<div class="account">
	<button
		class="avatar-btn"
		aria-haspopup="menu"
		aria-expanded={open}
		aria-label="Account"
		onclick={() => (open = !open)}
	>
		<Avatar {name} size={36} />
	</button>
	<Menu {open} onClose={() => (open = false)} label="Account" width="280px">
		{#if auth.email}
			<div class="who">{auth.email}</div>
			<hr />
		{/if}
		<a role="menuitem" href={link('/account')}><UserRound size={18} /> Your account</a>
		<button
			role="menuitem"
			onclick={() => prefs.setTheme(prefs.theme === 'dark' ? 'light' : 'dark')}
		>
			{#if prefs.theme === 'dark'}<Sun size={18} /> Light theme{:else}<Moon size={18} /> Dark theme{/if}
		</button>
		<button role="menuitem" onclick={classic}><LayoutTemplate size={18} /> Use classic look</button>
		<hr />
		<button role="menuitem" onclick={signOut}><LogOut size={18} /> Sign out</button>
	</Menu>
</div>

<style>
	.account {
		position: relative;
	}
	.avatar-btn {
		display: grid;
		place-items: center;
		width: var(--hit);
		height: var(--hit);
		border-radius: 50%;
	}
	.who {
		padding: 8px 12px;
		font-size: var(--fs-sm);
		color: var(--text-lo);
		overflow: hidden;
		text-overflow: ellipsis;
	}
	hr {
		border: 0;
		border-top: 1px solid var(--line-soft);
		margin: 6px 0;
	}
</style>
