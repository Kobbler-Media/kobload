<script lang="ts">
	import { page } from '$app/state';
	import { link } from '#lib/shell/link.js';

	const notFound = $derived(page.status === 404);
</script>

<svelte:head>
	<title>{notFound ? 'Not found' : 'Something went wrong'} · kobload</title>
</svelte:head>

<main class="error-page">
	<p class="code">{page.status}</p>
	<h1>{notFound ? "We couldn't find that" : 'Something went wrong'}</h1>
	<p class="msg">
		{#if notFound}
			It may have been removed, or the link is out of date.
		{:else}
			{page.error?.message ?? 'The server returned an error.'}
		{/if}
	</p>
	<div class="actions">
		{#if !notFound}<button class="btn btn-primary" onclick={() => location.reload()}>
				Try again
			</button>{/if}
		<a class="btn btn-quiet" href={link('/')}>Go to Home</a>
	</div>
</main>

<style>
	.error-page {
		min-height: 70dvh;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 12px;
		padding: 24px;
		text-align: center;
	}
	.code {
		font-family: var(--font-display);
		font-size: 64px;
		font-weight: 700;
		color: var(--text-xlo);
	}
	h1 {
		font-size: var(--fs-2xl);
	}
	.msg {
		color: var(--text-md);
		max-width: 480px;
	}
	.actions {
		display: flex;
		gap: 12px;
		margin-top: 12px;
	}
</style>
