<script lang="ts">
	import { CheckList, type Check } from '@koblibs/ui';
	import type { Checker } from './checker.svelte.js';

	let {
		checker,
		title,
		run,
		test
	}: {
		checker: Checker;
		/** "What NZBgeek told us"; none for a bare list. */
		title?: string;
		/** Ask /connect/check again now. */
		run?: () => void;
		/** The old Test call, used while /connect/check isn't available. */
		test?: () => Promise<Check[]>;
	} = $props();

	const canCheck = $derived(checker.available ? !!run : !!test);

	function go() {
		if (checker.available) run?.();
		else if (test) void checker.show(test);
	}
</script>

<div class="checks">
	{#if checker.items.length}
		<div class="box" aria-live="polite">
			{#if title}<h3>{title}</h3>{/if}
			<CheckList items={checker.items} label={title ?? 'Checks'} />
		</div>
	{/if}
	{#if canCheck}
		<div>
			<button type="button" class="btn btn-quiet btn-sm" onclick={go} disabled={checker.busy}>
				{checker.busy ? 'Checking…' : checker.available ? 'Check it now' : 'Test it'}
			</button>
		</div>
	{/if}
</div>

<style>
	.checks {
		display: flex;
		flex-direction: column;
		gap: 12px;
	}
	.box {
		padding: 16px;
		border-radius: var(--r2);
		border: 1px solid var(--line-soft);
		background: var(--elev2);
	}
	h3 {
		margin: 0 0 8px;
		font-family: var(--font);
		font-size: var(--fs-sm);
		font-weight: 650;
	}
</style>
