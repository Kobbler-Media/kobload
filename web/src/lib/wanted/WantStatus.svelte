<script lang="ts">
	import { formatAge } from '@koblibs/ui';
	import type { Want } from '#lib/api/wanted.js';
	import { shortDate } from './format.js';
	import { upgradeWindow, wantSentence } from './want.js';

	let { want, gotAt }: { want: Want; gotAt?: string } = $props();

	const win = $derived(upgradeWindow(want, gotAt));
	const ep = $derived(
		want.progress ??
			(want.episode_progress
				? { have: want.episode_progress.imported, total: want.episode_progress.total }
				: undefined)
	);
	const today = $derived(
		[
			'Today',
			want.last_checked_at ? `last checked ${formatAge(want.last_checked_at)}` : '',
			want.next_check_at ? `next ${shortDate(want.next_check_at)}` : ''
		]
			.filter(Boolean)
			.join(' · ')
	);
</script>

<section class="status">
	<p class="sentence">{wantSentence(want)}</p>
	{#if win}
		<div class="bar" role="img" aria-label="Upgrade window, {Math.round(win.at * 100)}% gone">
			<span class="fill" style:width="{win.at * 100}%"></span>
			<span class="mark" style:left="{win.at * 100}%"></span>
		</div>
		<div class="ends muted">
			<span>Got {want.have ?? 'it'} · {shortDate(win.from)}</span>
			<span>{today}</span>
			<span>Stops looking · {shortDate(win.until)}</span>
		</div>
	{:else if ep}
		<div class="bar" role="img" aria-label="Have {ep.have} of {ep.total} episodes">
			<span class="fill" style:width="{ep.total ? (ep.have / ep.total) * 100 : 0}%"></span>
		</div>
		<div class="ends muted">
			<span>Have {ep.have} of {ep.total} episodes</span>
			<span>{today === 'Today' ? '' : today}</span>
		</div>
	{:else if today !== 'Today'}
		<p class="muted small">{today.replace('Today · ', '')}</p>
	{/if}
</section>

<style>
	.status {
		display: grid;
		gap: var(--s3);
		padding: var(--s4);
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
	}
	.sentence {
		font-size: var(--fs-lg);
		font-weight: 600;
	}
	.bar {
		position: relative;
		height: 6px;
		border-radius: var(--pill);
		background: var(--progress-track);
	}
	.fill {
		position: absolute;
		inset: 0 auto 0 0;
		border-radius: inherit;
		background: var(--ok);
	}
	.mark {
		position: absolute;
		top: -5px;
		width: 2px;
		height: 16px;
		background: var(--text-hi);
	}
	.ends {
		display: flex;
		justify-content: space-between;
		gap: var(--s3);
		font-size: var(--fs-xs);
	}
	.small {
		font-size: var(--fs-sm);
	}
	@media (max-width: 720px) {
		.ends {
			flex-direction: column;
			gap: 4px;
		}
	}
</style>
