<script lang="ts">
	import type { AliasScope, ReviewItem } from '#lib/api/review.js';
	import { SCOPE_NAME } from './review.js';

	let {
		scopes,
		suggested,
		busy = false,
		onsave,
		oncancel
	}: {
		scopes: ReviewItem['scopes'];
		suggested: string;
		busy?: boolean;
		onsave: (scope: AliasScope, alias: string) => void;
		oncancel: () => void;
	} = $props();

	const id = $props.id();
	let alias = $derived(suggested);
	let scope = $derived<AliasScope | ''>(scopes[0]?.scope ?? '');

	function submit(e: SubmitEvent) {
		e.preventDefault();
		if (scope && alias.trim()) onsave(scope, alias.trim());
	}
</script>

<form class="remember" onsubmit={submit}>
	<label class="field">
		<span>Name to remember</span>
		<input id="{id}-alias" class="input" bind:value={alias} autocomplete="off" spellcheck="false" />
	</label>
	<label class="field">
		<span>Use it for</span>
		<select class="select" bind:value={scope}>
			{#each scopes as o (o.scope)}
				<option value={o.scope}>{o.label} ({SCOPE_NAME[o.scope].toLowerCase()})</option>
			{/each}
		</select>
	</label>
	<div class="row">
		<button class="btn btn-quiet btn-sm" type="submit" disabled={busy || !alias.trim() || !scope}>
			Remember
		</button>
		<button class="btn btn-ghost btn-sm" type="button" onclick={oncancel}>Cancel</button>
	</div>
</form>

<style>
	.remember {
		display: grid;
		grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
		gap: var(--s3);
		align-items: end;
		padding: var(--s3);
		border-radius: var(--r2);
		background: var(--elev2);
	}
	.field {
		display: grid;
		gap: 6px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.row {
		grid-column: 1 / -1;
		display: flex;
		gap: var(--s2);
	}
	@media (max-width: 600px) {
		.remember {
			grid-template-columns: 1fr;
		}
	}
</style>
