<script lang="ts">
	import { untrack } from 'svelte';
	import { Confirm, EmptyState, toasts } from '@koblibs/ui';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { forgetLearnedAlias, type LearnedAlias } from '#lib/api/logs.js';
	import { link } from '#lib/shell/link.js';
	import { when } from '#lib/troubleshoot/time.js';
	import ToolHead from '#lib/troubleshoot/ToolHead.svelte';

	let { data } = $props();

	let aliases = $state.raw<LearnedAlias[]>(untrack(() => data.aliases));
	let q = $state('');
	let forgetting = $state<LearnedAlias | null>(null);

	const SCOPE: Record<string, string> = {
		tv_show: 'Show',
		title: 'Title',
		sport_want: 'Sport',
		sport_league: 'League',
		sport_location: 'Place'
	};
	const shown = $derived(
		q.trim()
			? aliases.filter((a) =>
					[a.alias, a.scope_label].some((v) => v.toLowerCase().includes(q.trim().toLowerCase()))
				)
			: aliases
	);

	async function forget(a: LearnedAlias) {
		await forgetLearnedAlias(a.id);
		aliases = aliases.filter((x) => x.id !== a.id);
		forgetting = null;
		toasts.show(`Forgot "${a.alias}".`);
	}
</script>

<div class="page">
	<ToolHead
		back={link('/troubleshoot')}
		title="Remembered names"
		sub="Other names kobload learned for things you want, from your answers in Wanted. A release using one of these names counts as a match."
	/>

	<div class="list-tools">
		<label class="list-search">
			<SearchIcon size={18} aria-hidden="true" />
			<span class="sr-only">Filter names</span>
			<input class="input" type="search" placeholder="Name or title" bind:value={q} />
		</label>
	</div>

	{#if shown.length}
		<ul class="rows">
			{#each shown as a (a.id)}
				<li>
					<div>
						<strong>{a.alias}</strong>
						<span>{SCOPE[a.scope] ?? a.scope}: {a.scope_label} · learned {when(a.created_at)}</span>
					</div>
					<button class="btn btn-ghost btn-sm" onclick={() => (forgetting = a)}>Forget</button>
				</li>
			{/each}
		</ul>
	{:else}
		<EmptyState
			title={aliases.length ? 'Nothing matches' : 'No remembered names'}
			detail={aliases.length
				? 'Try another word.'
				: 'When you say "Yes, that\'s right" to a name kobload wasn\'t sure about, it remembers it here.'}
		/>
	{/if}
</div>

{#if forgetting}
	{const a = $derived(forgetting)}
	<Confirm
		title="Forget this name?"
		message={`Releases called "${a.alias}" stop counting as ${a.scope_label}. You can teach it again from Wanted.`}
		confirmLabel="Forget"
		onConfirm={() => forget(a)}
		onCancel={() => (forgetting = null)}
	/>
{/if}

<style>
	.list-tools {
		margin-bottom: 20px;
	}
	.rows {
		list-style: none;
		padding: 0;
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		border-radius: var(--r3);
		padding: 4px 20px;
	}
	li {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		padding: 12px 0;
	}
	li + li {
		border-top: 1px solid var(--line-soft);
	}
	li div {
		display: grid;
		min-width: 0;
	}
	strong {
		font-weight: 650;
		overflow-wrap: anywhere;
	}
	span {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
</style>
