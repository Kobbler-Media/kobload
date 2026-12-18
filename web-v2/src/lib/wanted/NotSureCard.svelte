<script lang="ts">
	import { ReleaseName, toasts } from '@koblibs/ui';
	import { ApiError } from '#lib/api/client.js';
	import { forgetLearnedAlias, type LearnedAlias } from '#lib/api/logs.js';
	import {
		confirmReview,
		dismissReview,
		notIt,
		rememberName,
		type AliasScope,
		type ReviewItem
	} from '#lib/api/review.js';
	import Card from './Card.svelte';
	import Explain from './Explain.svelte';
	import RememberForm from './RememberForm.svelte';
	import ReviewHead from './ReviewHead.svelte';
	import { confirmFallback, grabSpans, reviewBody } from './review.js';

	let { item, onchange }: { item: ReviewItem; onchange: () => void } = $props();

	const grab = $derived(item.detail.grab);
	let busy = $state(false);
	let remembering = $state(false);
	let explain = $state(false);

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

	function offerUndo(remembered: LearnedAlias[]) {
		if (!remembered.length) return toasts.show('Thanks. Marked as right.');
		const names = remembered.map((a) => `"${a.alias}"`).join(', ');
		toasts.show(`Thanks. We'll remember ${names} for ${item.detail.want}.`, {
			ms: 8000,
			action: {
				label: 'Undo',
				run: () =>
					void Promise.all(remembered.map((a) => forgetLearnedAlias(a.id)))
						.then(() => toasts.show('Forgotten again.'))
						.catch((e) => toasts.error("Couldn't undo that", e))
			}
		});
	}

	// The API's confirm remembers the unplaced words in one go; until it lands, remember the
	// suggested name and close the item ourselves.
	const yes = () =>
		run(async () => {
			try {
				const r = await confirmReview(item.id);
				offerUndo(r?.remembered ?? []);
				return;
			} catch (e) {
				if (!(e instanceof ApiError) || (e.status !== 404 && e.status !== 405)) throw e;
			}
			const plan = confirmFallback(item);
			const remembered = plan ? [await rememberName(item.id, plan.scope, plan.alias)] : [];
			await dismissReview(item.id);
			offerUndo(remembered);
		}, "Couldn't mark it as right");

	const no = () =>
		run(async () => {
			if (!grab) return;
			await notIt(item.id, grab.release_key);
			toasts.show("Blocked that one. We'll look for another.");
		}, "Couldn't turn it down");

	const dismiss = () => run(() => dismissReview(item.id), "Couldn't dismiss it");

	const remember = (scope: AliasScope, alias: string) =>
		run(async () => {
			remembering = false;
			const a = await rememberName(item.id, scope, alias);
			offerUndo([a]);
		}, "Couldn't remember that name");
</script>

<Card>
	<ReviewHead {item} />
	<p class="body">{reviewBody(item)}</p>
	{#if grab}
		<div class="name"><ReleaseName spans={grabSpans(item)} /></div>
		{#if grab.explanation}
			<button
				class="link"
				type="button"
				aria-expanded={explain}
				onclick={() => (explain = !explain)}
			>
				{explain ? 'Hide how it matched' : 'How it matched'}
			</button>
			{#if explain}<Explain explanation={grab.explanation} />{/if}
		{/if}
	{/if}
	{#if remembering}
		<RememberForm
			scopes={item.scopes}
			suggested={grab?.suggested_alias ?? ''}
			{busy}
			onsave={remember}
			oncancel={() => (remembering = false)}
		/>
	{/if}
	<div class="actions">
		<button class="btn btn-primary btn-sm" type="button" disabled={busy || !grab} onclick={yes}>
			Yes, that's right
		</button>
		<button class="btn btn-quiet btn-sm" type="button" disabled={busy || !grab} onclick={no}>
			No, find another
		</button>
		{#if item.scopes.length && !remembering}
			<button
				class="btn btn-ghost btn-sm"
				type="button"
				disabled={busy}
				onclick={() => (remembering = true)}
			>
				Remember a name
			</button>
		{/if}
		<button class="btn btn-ghost btn-sm end" type="button" disabled={busy} onclick={dismiss}>
			Dismiss
		</button>
	</div>
</Card>

<style>
	.name {
		padding: var(--s3);
		border-radius: var(--r2);
		border: 1px solid var(--line-soft);
		background: var(--bg);
		overflow-wrap: anywhere;
	}
</style>
