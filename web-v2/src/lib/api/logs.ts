import { del, get, post, put } from './client.js';

export type SessionListItem = {
	id: string;
	trigger_type: string;
	watch_pattern_id: string | null;
	indexer_source_id: string | null;
	is_test: boolean;
	outcome: string | null;
	download_id: string | null;
	releases_evaluated: number;
	search_queries: string[] | null;
	error_message: string | null;
	started_at: string;
	finished_at: string | null;
	duration_ms: number | null;
	created_at: string;
	pattern_name: string | null;
	source_name: string | null;
	pattern_metadata: Record<string, unknown> | null;
};

export type ProviderCall = {
	id: string;
	indexer_source_id: string | null;
	source_name: string;
	handler_type: string;
	search_type: string | null;
	query: string | null;
	categories: unknown;
	external_ids: unknown;
	results_count: number;
	results_after_dedup: number;
	status: string;
	error_message: string | null;
	duration_ms: number | null;
};

export type Breakdown = {
	total: number;
	rejected?: boolean;
	rejected_reason?: string | null;
} & Record<string, number | boolean | string | null | undefined>;

export type Structural = {
	checked: boolean;
	matched: boolean;
	reject_reason?: string | null;
	parsed_season?: number | null;
	parsed_episode?: number | null;
	parsed_year?: number | null;
	parsed_title?: string | null;
	want_season?: number | null;
	want_episode?: number | null;
	want_year?: number | null;
};

export type MatchExplanation = {
	matched: { slot: string; value: string; alias?: string; weak?: boolean }[];
	contradictions: { slot: string; value: string }[];
	unexplained: string[];
};

export type LoggedRelease = {
	id: string;
	provider_call_id: string | null;
	release_title: string;
	release_guid: string | null;
	release_size: number | null;
	protocol: string | null;
	indexer_name: string | null;
	match_score: number | null;
	matched_pattern: string | null;
	match_mode: string | null;
	quality_score: number | null;
	quality_score_breakdown: Breakdown | null;
	total_score: number | null;
	parsed_quality: Record<string, unknown> | null;
	structural_result: Structural | null;
	match_explanation: MatchExplanation | null;
	decision: string;
	decision_reason: string | null;
	episode_key: string | null;
	is_best: boolean;
	release_data: unknown;
	/** 0..100, 0 when ruled out; the raw *_score fields above are on the engine's own scale. */
	score: number;
	match_percent: number | null;
	/** How score was built: key is match, tie_breakers or a quality_score_breakdown key. */
	score_parts: { key: string; points: number }[];
};

export type SessionDetail = SessionListItem & {
	provider_calls: ProviderCall[];
	releases: LoggedRelease[];
};

export type LogSettings = {
	search_logging_enabled: boolean;
	feed_logging_enabled: boolean;
	debrid_logging_enabled: boolean;
};

export type LearnedAlias = {
	id: string;
	scope: string;
	scope_key: string;
	scope_label: string;
	alias: string;
	created_at: string;
};

export const listSessions = (
	q: {
		trigger_type?: string;
		is_test?: boolean;
		watch_pattern_id?: string;
		limit?: number;
		offset?: number;
	} = {}
) => get<SessionListItem[]>('/api/v1/decision-logs/sessions', q);
export const getSession = (id: string) =>
	get<SessionDetail>(`/api/v1/decision-logs/sessions/${id}`);
export const exportSession = (id: string) =>
	get<unknown>(`/api/v1/decision-logs/sessions/${id}/export`);
export const deleteSession = (id: string) => del<void>(`/api/v1/decision-logs/sessions/${id}`);
export const clearSessions = (triggerTypes: string) =>
	del<{ deleted: number }>('/api/v1/decision-logs/sessions', { trigger_type: triggerTypes });

export const getLogSettings = () => get<LogSettings>('/api/v1/decision-logs/settings');
export const setLogSettings = (s: Partial<LogSettings>) =>
	put<void>('/api/v1/decision-logs/settings', s);

/** A dry run of a want against one pasted release name; opens as a test session. */
export const scoreAgainstWant = (patternId: string, releaseName: string) =>
	post<{ session_id: string }>(`/api/v1/admin/watch/${patternId}/test`, {
		release_string: releaseName
	});

export const listLearnedAliases = () => get<LearnedAlias[]>('/api/v1/learned-aliases');
export const forgetLearnedAlias = (id: string) => del<void>(`/api/v1/learned-aliases/${id}`);
