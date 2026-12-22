<script lang="ts">
	import { toasts } from '@koblibs/ui';
	import { forgetLearnedAlias } from '#lib/api/logs.js';
	import {
		dismissReview,
		grabCandidate,
		notIt,
		rememberName,
		type AliasScope,
		type ReviewItem
	} from '#lib/api/review.js';
	import Card from './Card.svelte';
	import Explain from './Explain.svelte';
	import RememberForm from './RememberForm.svelte';
	import ReviewHead from './ReviewHead.svelte';
	import { candidateRows, reviewBody } from './review.js';

	const SHOWN = 3;

	let { item, onchange }: { item: ReviewItem; onchange: () => void } = $props();

	const rows = $derived(candidateRows(item));
	let all = $state(false);
	let open = $state<string | null>(null);
	let remembering = $state<string | null>(null);
	let busy = $state(false);

	const shown = $derived(all ? rows : rows.slice(0, SHOWN));
	const more = $derived(rows.length - SHOWN);
	const explanation = (key: string) =>
		item.detail.candidates.find((c) => c.release_key === key)?.explanation ?? null;

	async function run(fn: () => Promise<void>, fail: string) {
		busy = true;
		try {
			await fn();
			onchange();
		} catch (e) {
			toasts.error(fail, e);
		} finally {
			busy = false;
		}
	}

	const grab = (key: string) =>
		run(async () => {
			await grabCandidate(item.id, key);
			toasts.show('Grabbed. It shows up in Downloads.');
		}, "Couldn't grab it");

	const notThis = (key: string) => run(() => notIt(item.id, key), "Couldn't turn it down");
	const dismiss = () => run(() => dismissReview(item.id), "Couldn't dismiss it");

	const remember = (scope: AliasScope, alias: string) =>
		run(async () => {
			remembering = null;
			const a = await rememberName(item.id, scope, alias);
			toasts.show(`We'll remember "${a.alias}" for ${a.scope_label}.`, {
				ms: 8000,
				action: {
					label: 'Undo',
					run: () =>
						void forgetLearnedAlias(a.id).catch((e) => toasts.error("Couldn't undo that", e))
				}
			});
		}, "Couldn't remember that name");
</script>

<Card>
	<ReviewHead {item} />
	<p class="body">{reviewBody(item)}</p>
	{#if rows.length}
		<ul class="cands">
			{#each shown as r (r.key)}
				{const why = $derived(explanation(r.key))}
				<li>
					<div class="cand">
						<div class="txt">
							{#if why || item.scopes.length}
								<button
									class="title"
									type="button"
									aria-expanded={open === r.key}
									onclick={() => (open = open === r.key ? null : r.key)}
								>
									{r.title}
								</button>
							{:else}
								<p class="title">{r.title}</p>
							{/if}
							<p class="muted note">{r.note}</p>
						</div>
						<button
							class="btn btn-quiet btn-sm"
							type="button"
							disabled={busy}
							onclick={() => grab(r.key)}
						>
							Grab
						</button>
						<button
							class="btn btn-ghost btn-sm"
							type="button"
							disabled={busy}
							onclick={() => notThis(r.key)}
						>
							Not it
						</button>
					</div>
					{#if open === r.key}
						<div class="more">
							{#if why}<Explain explanation={why} />{/if}
							{#if remembering === r.key}
								<RememberForm
									scopes={item.scopes}
									suggested={r.suggested}
									{busy}
									onsave={remember}
									oncancel={() => (remembering = null)}
								/>
							{:else if item.scopes.length}
								<button class="link" type="button" onclick={() => (remembering = r.key)}>
									Remember this name
								</button>
							{/if}
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
	<div class="actions">
		{#if more > 0}
			<button class="link" type="button" onclick={() => (all = !all)}>
				{all ? 'Show fewer' : more === 1 ? 'One more near miss' : `${more} more near misses`}
			</button>
		{/if}
		<button class="btn btn-ghost btn-sm end" type="button" disabled={busy} onclick={dismiss}>
			Dismiss
		</button>
	</div>
</Card>

<style>
	.cands {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li + li {
		border-top: 1px solid var(--line-soft);
	}
	.cand {
		display: flex;
		align-items: center;
		gap: var(--s2);
		padding: var(--s2) 0;
	}
	.txt {
		flex: 1;
		min-width: 0;
	}
	.title {
		display: block;
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: var(--fs-sm);
		font-weight: 600;
		text-align: left;
		color: var(--text-hi);
	}
	button.title {
		position: relative;
		min-height: 32px;
	}
	button.title::after {
		content: '';
		position: absolute;
		inset: -6px 0;
	}
	button.title:hover {
		text-decoration: underline;
	}
	.note {
		font-size: var(--fs-xs);
	}
	.more {
		display: grid;
		gap: var(--s2);
		padding: 0 0 var(--s3);
	}
</style>
