import type { ReviewItem } from '#lib/api/review.js';
import type { Want, WatchMatch } from '#lib/api/wanted.js';

export function want(over: Partial<Want> = {}): Want {
	return {
		id: 'w1',
		source_system: 'kobbler',
		source_id: 'movie:1',
		callback_url: 'http://kobbler/cb',
		patterns: [],
		media_want: { kind: 'movie', title: 'Dune: Part Three', year: 2026, quality_profile_id: 'p1' },
		match_mode: 'fuzzy',
		min_score: 0.7,
		media_type_id: null,
		auto_download: true,
		metadata: null,
		enabled: true,
		upgrade_allowed: true,
		upgrade_until: null,
		status: 'searching',
		created_at: '2026-12-03T10:00:00Z',
		updated_at: '2026-12-03T10:00:00Z',
		...over
	};
}

export function match(over: Partial<WatchMatch> = {}): WatchMatch {
	return {
		id: 'm1',
		watch_pattern_id: 'w1',
		indexer_source_id: null,
		release_guid: 'g1',
		release_title: 'Dune.Part.Three.2026.720p.WEB',
		release_data: { indexer: 'altHUB', size: 2 * 1024 ** 3 },
		match_score: 0.71,
		matched_pattern: null,
		action: 'downloaded',
		download_id: 'd1',
		callback_sent_at: null,
		callback_error: null,
		quality_score: null,
		rejected: false,
		rejected_at: null,
		held: false,
		hold_until: null,
		created_at: '2026-12-17T10:00:00Z',
		import_confirmed_at: null,
		...over
	};
}

export function reviewItem(
	over: Partial<ReviewItem> = {},
	detail: Partial<ReviewItem['detail']> = {}
): ReviewItem {
	return {
		id: 'r1',
		kind: 'doubtful',
		watch_pattern_id: 'w1',
		source_system: 'kobbler',
		source_id: 'sport:1',
		created_at: '2026-11-16T10:00:00Z',
		scopes: [{ scope: 'sport_want', label: 'MotoGP 2026, Valencia' }],
		...over,
		detail: {
			want: 'MotoGP 2026, Valencia',
			media_kind: 'sports',
			due_at: null,
			candidates: [],
			grab: null,
			...detail
		}
	};
}
