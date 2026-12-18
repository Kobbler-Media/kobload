<script lang="ts">
	import { StatusPill } from '@koblibs/ui';
	import type { ReviewItem } from '#lib/api/review.js';
	import KindTile from '#lib/ui/KindTile.svelte';
	import { pill } from '#lib/ui/tone.js';
	import { route } from '#lib/shell/link.js';
	import { reviewKind, reviewPill, reviewSub } from './review.js';

	let { item }: { item: ReviewItem } = $props();
</script>

<header class="head">
	<KindTile kind={reviewKind(item)} />
	<div class="what">
		<h3><a href={route('/wanted/[id]', { id: item.watch_pattern_id })}>{item.detail.want}</a></h3>
		<p class="muted">{reviewSub(item)}</p>
	</div>
	<StatusPill {...pill(reviewPill(item))} />
</header>

<style>
	.head {
		display: flex;
		align-items: flex-start;
		gap: var(--s3);
	}
	.what {
		flex: 1;
		min-width: 0;
	}
	h3 {
		font-size: var(--fs-lg);
		line-height: 1.25;
	}
	h3 a:hover {
		text-decoration: underline;
	}
	p {
		font-size: var(--fs-sm);
	}
</style>
