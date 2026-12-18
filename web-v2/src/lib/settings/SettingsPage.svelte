<script lang="ts">
	import type { Snippet } from 'svelte';
	import ChevronLeft from '@lucide/svelte/icons/chevron-left';
	import { advanced, Switch } from '@koblibs/ui';
	import { link } from '#lib/shell/link.js';

	let { title, help, children }: { title: string; help: string; children: Snippet } = $props();
</script>

<svelte:head><title>{title} · Settings · kobload</title></svelte:head>

<div class="page">
	<a class="back" href={link('/settings')}><ChevronLeft size={18} /> Settings</a>
	<header class="page-head">
		<div>
			<h1>{title}</h1>
			<p class="muted">{help}</p>
		</div>
		<label class="adv">
			<span>Advanced</span>
			<Switch
				checked={advanced.on}
				label="Show advanced settings"
				onchange={(v) => advanced.set(v)}
			/>
		</label>
	</header>
	{@render children()}
</div>

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		min-height: var(--hit);
		color: var(--text-lo);
		font-weight: 600;
		font-size: var(--fs-sm);
	}
	.page-head {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 16px;
		flex-wrap: wrap;
		margin-bottom: 20px;
	}
	.adv {
		display: flex;
		align-items: center;
		gap: 10px;
		font-weight: 600;
		color: var(--text-md);
	}
</style>
