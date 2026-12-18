<script lang="ts">
	import '@fontsource-variable/inter';
	import '@fontsource-variable/inter-tight';
	import '@koblibs/ui/styles/base.css';
	import { onMount } from 'svelte';
	import { asset } from '$app/paths';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { Splash, Toaster } from '@koblibs/ui';
	import { setUnauthorizedHandler } from '#lib/api/client.js';
	import { auth } from '#lib/state/auth.svelte.js';
	import { routePath } from '#lib/shell/active.js';
	import { link } from '#lib/shell/link.js';
	import { followPreferences } from '#lib/shell/switch.js';

	let { children } = $props();

	const onLogin = $derived(routePath(page.route.id) === '/login');
	let reloading = $state(false);

	onMount(() => {
		setUnauthorizedHandler(() => auth.markSignedOut());
		void auth.refresh();
		return () => setUnauthorizedHandler(null);
	});

	$effect(() => {
		if (auth.status === 'authed') reloading = followPreferences(auth.me?.preferences);
	});

	$effect(() => {
		if (auth.status === 'anon' && !onLogin) {
			void goto(link('/login', { next: page.url.pathname + page.url.search }), {
				replaceState: true
			});
		}
	});

	// While the API is down, keep probing so the app recovers on its own.
	$effect(() => {
		if (auth.status !== 'unreachable') return;
		const t = setInterval(() => void auth.refresh(), 5000);
		return () => clearInterval(t);
	});
</script>

{#if onLogin}
	{@render children()}
{:else if auth.status === 'loading' || reloading}
	<Splash logo={asset('brand.svg')} name="kobload" />
{:else if auth.status === 'unreachable'}
	<Splash logo={asset('brand.svg')} name="kobload" unreachable onRetry={() => auth.refresh()} />
{:else if auth.status === 'authed'}
	{@render children()}
{/if}

<Toaster />
