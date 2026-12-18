<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import type { ResolvedPathname } from '$app/types';
	import BrandMark from '#lib/shell/BrandMark.svelte';
	import { link } from '#lib/shell/link.js';
	import { auth } from '#lib/state/auth.svelte.js';

	let email = $state('');
	let password = $state('');
	let error = $state('');
	let busy = $state(false);

	function nextPath(): ResolvedPathname {
		const next = page.url.searchParams.get('next');
		// Only same-app paths: an absolute or protocol-relative URL here is an open redirect.
		return next && next.startsWith('/') && !next.startsWith('//') && !next.startsWith('/login')
			? // The root layout sets it from page.url, which already carries the base path.
				(next as ResolvedPathname)
			: link('/');
	}

	$effect(() => {
		if (auth.status === 'authed') void goto(nextPath(), { replaceState: true });
	});

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			await auth.login(email.trim(), password);
		} catch (err) {
			error = err instanceof Error ? err.message : 'Sign in failed.';
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Sign in · kobload</title></svelte:head>

<main class="login">
	<form onsubmit={submit} aria-labelledby="login-title">
		<div class="brand"><BrandMark size={44} /></div>
		<h1 id="login-title">Sign in to kobload</h1>
		{#if auth.status === 'unreachable'}
			<p class="err" role="alert">
				The server isn't answering right now. You can still try to sign in.
			</p>
		{/if}
		<label>
			<span>Email</span>
			<input class="input" type="email" autocomplete="username" required bind:value={email} />
		</label>
		<label>
			<span>Password</span>
			<input
				class="input"
				type="password"
				autocomplete="current-password"
				required
				bind:value={password}
			/>
		</label>
		{#if error}<p class="err" role="alert">{error}</p>{/if}
		<button class="btn btn-primary" type="submit" disabled={busy}>
			{busy ? 'Signing in…' : 'Sign in'}
		</button>
	</form>
</main>

<style>
	.login {
		min-height: 100dvh;
		display: grid;
		place-items: center;
		padding: 24px;
		background:
			radial-gradient(
				ellipse at 30% 0%,
				color-mix(in srgb, var(--acc-down) 12%, transparent),
				transparent 60%
			),
			var(--bg);
	}
	form {
		width: min(380px, 100%);
		display: flex;
		flex-direction: column;
		gap: 16px;
		padding: 32px;
		border-radius: var(--r4);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		box-shadow: var(--shadow-lift);
	}
	.brand {
		align-self: center;
	}
	h1 {
		font-size: var(--fs-xl);
		text-align: center;
		margin-bottom: 8px;
	}
	label {
		display: flex;
		flex-direction: column;
		gap: 6px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.err {
		color: var(--err);
		font-size: var(--fs-sm);
	}
	.btn {
		margin-top: 8px;
	}
</style>
