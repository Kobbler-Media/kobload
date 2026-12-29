<script lang="ts">
	import '@fontsource-variable/inter';
	import '@fontsource-variable/inter-tight';
	import '@koblibs/ui/styles/base.css';
	import { onMount } from 'svelte';
	import { asset } from '$app/paths';
	import { beforeNavigate, goto } from '$app/navigation';
	import { page } from '$app/state';
	import { closeTopOverlay, hasOpenOverlays, Splash, Toaster } from '@koblibs/ui';
	import { setUnauthorizedHandler } from '#lib/api/client.js';
	import { auth } from '#lib/state/auth.svelte.js';
	import { routePath } from '#lib/shell/active.js';
	import { link } from '#lib/shell/link.js';
	import { followTheme } from '#lib/shell/theme.js';

	let { children } = $props();

	const onLogin = $derived(routePath(page.route.id) === '/login');

	onMount(() => {
		setUnauthorizedHandler(() => auth.markSignedOut());
		void auth.refresh();
		if ('serviceWorker' in navigator)
			navigator.serviceWorker
				.register(asset('sw.js'))
				.catch((e) => console.warn('No service worker', e));
		return () => setUnauthorizedHandler(null);
	});

	// Back closes what is open on top before it leaves the page.
	beforeNavigate(({ type, cancel }) => {
		if (type !== 'popstate' || !hasOpenOverlays()) return;
		cancel();
		closeTopOverlay();
	});

	$effect(() => {
		if (auth.status === 'authed') followTheme(auth.me?.preferences?.theme);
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
{:else if auth.status === 'loading'}
	<Splash logo={asset('brand.png')} name="kobload" />
{:else if auth.status === 'unreachable'}
	<Splash logo={asset('brand.png')} name="kobload" unreachable onRetry={() => auth.refresh()} />
{:else if auth.status === 'authed'}
	{@render children()}
{/if}

<Toaster />
