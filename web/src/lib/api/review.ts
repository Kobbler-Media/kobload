import { get, post } from './client.js';
import type { LearnedAlias } from './logs.js';
import type { NameSpan } from './types.js';

export type AliasScope = 'tv_show' | 'title' | 'sport_want' | 'sport_league' | 'sport_location';

export type Explanation = {
	matched: { slot: string; value: string; alias?: string; weak?: boolean }[];
	contradictions: { slot: string; value: string }[];
	unexplained: string[];
};

export type Candidate = {
	release_key: string;
	title: string;
	size: number | null;
	published_at: string | null;
	indexer: string;
	protocol: string;
	similarity: number;
	explanation: Explanation | null;
	suggested_alias: string | null;
};

export type ReviewGrab = {
	watch_match_id: string;
	release_key: string;
	title: string;
	match_score: number;
	matched_pattern: string | null;
	explanation: Explanation | null;
	unexplained: string[];
	runner_up: { watch_pattern_id: string; want: string; match_score: number } | null;
	suggested_alias: string | null;
};

export type ReviewItem = {
	id: string;
	kind: 'missed' | 'doubtful';
	watch_pattern_id: string;
	source_system: string;
	source_id: string;
	created_at: string;
	detail: {
		want: string;
		media_kind: string;
		due_at: string | null;
		candidates: Candidate[];
		grab: ReviewGrab | null;
	};
	scopes: { scope: AliasScope; label: string }[];
	/** api-contract.md: the grabbed or best release name, marked up by the server. */
	spans?: NameSpan[];
};

export const listReview = () => get<{ items: ReviewItem[] }>('/api/v1/review');
export const reviewCount = () => get<{ open: number }>('/api/v1/review/count');
/** Yes, that's right: closes the item and remembers its unplaced words. */
export const confirmReview = (id: string) =>
	post<{ remembered?: LearnedAlias[] } | undefined>(`/api/v1/review/${id}/confirm`);
export const grabCandidate = (id: string, releaseKey: string) =>
	post<{ download_id: string }>(`/api/v1/review/${id}/grab`, { release_key: releaseKey });
export const notIt = (id: string, releaseKey: string) =>
	post<void>(`/api/v1/review/${id}/not-it`, { release_key: releaseKey });
export const rememberName = (id: string, scope: AliasScope, alias: string) =>
	post<LearnedAlias>(`/api/v1/review/${id}/remember`, { scope, alias });
export const dismissReview = (id: string) => post<void>(`/api/v1/review/${id}/dismiss`);
