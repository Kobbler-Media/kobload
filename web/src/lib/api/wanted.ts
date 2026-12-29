import { ApiError, get, patch, post, put } from './client.js';
import type { Kind, Pill, WantState } from './types.js';

export const WANTED_STREAM = '/api/v1/watch/stream';
export const MATCHES_STREAM = '/api/v1/watch-matches/stream';

/** What Kobbler sent, as kobload stores it (nats-jobs MediaWant): tagged by kind. */
export type MediaWant = { kind: string; quality_profile_id?: string | null } & Record<
	string,
	unknown
>;

export type EpisodeProgress = { total: number; imported: number; downloading: number };

/** A blocked release (watch_patterns.excluded_releases). */
export type BlockedRelease = { key: string; title: string; reason?: string; at?: string };

export type Want = {
	id: string;
	source_system: string;
	source_id: string;
	callback_url: string;
	patterns: string[];
	media_want?: MediaWant;
	match_targets?: unknown[];
	match_mode: string;
	min_score: number | null;
	media_type_id: string | null;
	auto_download: boolean;
	metadata: Record<string, unknown> | null;
	enabled: boolean;
	upgrade_allowed: boolean;
	upgrade_until: string | null;
	/** v1's computed status: searching | downloading | upgrading | satisfied | paused | held. */
	status: string;
	episode_progress?: EpisodeProgress;
	created_at: string;
	updated_at: string;
	// api-contract.md "GET /watch items gain"; optional until the API sends them.
	state?: WantState;
	state_sentence?: string;
	next_check_at?: string;
	last_checked_at?: string;
	have?: string;
	progress?: { have: number; total: number };
	pill?: Pill;
	title?: string;
	kind?: Kind;
	what?: string;
	search_interval_hours?: number;
	excluded_releases?: BlockedRelease[];
};

export type WantPage = { items: Want[]; next_cursor: string | null };

export type WatchMatch = {
	id: string;
	watch_pattern_id: string | null;
	indexer_source_id: string | null;
	release_guid: string;
	release_title: string;
	release_data: Record<string, unknown> | null;
	match_score: number;
	matched_pattern: string | null;
	action: string;
	download_id: string | null;
	callback_sent_at: string | null;
	callback_error: string | null;
	quality_score: number | null;
	rejected: boolean;
	rejected_at: string | null;
	rejected_reason?: string;
	held: boolean;
	hold_until: string | null;
	created_at: string;
	import_confirmed_at: string | null;
	episode_key?: string;
	/** Only from GET /watch-matches, not from the live stream. */
	want_title?: string;
};

export type MatchEvent =
	{ type: 'snapshot'; matches: WatchMatch[] } | { type: 'created'; watch_match: WatchMatch };

export type MatchPage = { items: WatchMatch[]; next_cursor: string | null };

export type WantEvent =
	| { type: 'snapshot'; patterns: Want[] }
	| { type: 'created'; watch_pattern: Want }
	| { type: 'updated'; watch_pattern: Want }
	| { type: 'deleted'; id: string };

/** PUT /watch/{id} replaces every field kobload lets you change. */
export type WantUpdate = Pick<
	Want,
	| 'source_system'
	| 'source_id'
	| 'callback_url'
	| 'patterns'
	| 'match_targets'
	| 'match_mode'
	| 'media_type_id'
	| 'auto_download'
	| 'metadata'
	| 'enabled'
	| 'upgrade_allowed'
> & { media_want: MediaWant | null; min_score: number };

export type WantPatch = {
	enabled?: boolean;
	upgrade_until?: string | null;
	search_interval_hours?: number;
};

const enc = encodeURIComponent;

export const listWanted = (
	q: {
		cursor?: string;
		limit?: number;
		search?: string;
		source_system?: string;
		enabled?: boolean;
	} = {}
) => get<WantPage>('/api/v1/watch', q);

/** Every want, page by page (the API caps a page at 100). */
export async function listAllWanted(onPage?: (items: Want[]) => void): Promise<Want[]> {
	const all: Want[] = [];
	let cursor: string | undefined;
	do {
		const page = await listWanted({ cursor, limit: 100 });
		all.push(...page.items);
		onPage?.(page.items);
		cursor = page.next_cursor ?? undefined;
	} while (cursor);
	return all;
}

export const getWantById = (id: string) =>
	get<{ pattern: Want; matches: WatchMatch[] }>(`/api/v1/watch/${id}`);

/** One want by id. Until GET /watch/{id} lands (axum answers 405 on the PUT/PATCH route),
 *  it is found by paging the list. */
export async function findWant(id: string): Promise<Want | undefined> {
	try {
		return (await getWantById(id)).pattern;
	} catch (e) {
		if (!(e instanceof ApiError) || (e.status !== 404 && e.status !== 405)) throw e;
	}
	let cursor: string | undefined;
	do {
		const page = await listWanted({ cursor, limit: 100 });
		const hit = page.items.find((w) => w.id === id);
		if (hit) return hit;
		cursor = page.next_cursor ?? undefined;
	} while (cursor);
	return undefined;
}

export const getWantDetail = (w: Pick<Want, 'source_system' | 'source_id'>) =>
	get<{ pattern: Want; matches: WatchMatch[] }>(
		`/api/v1/watch/${enc(w.source_system)}/${enc(w.source_id)}/detail`
	);

export const updateWant = (id: string, body: WantUpdate) => put<Want>(`/api/v1/watch/${id}`, body);
export const patchWant = (id: string, body: WantPatch) => patch<Want>(`/api/v1/watch/${id}`, body);
export const deleteWants = (ids: string[]) =>
	post<{ deleted: number }>('/api/v1/watch/bulk-delete', { ids });

export const searchNow = (w: Pick<Want, 'source_system' | 'source_id'>) =>
	post<{ found?: boolean }>(`/api/v1/watch/${enc(w.source_system)}/${enc(w.source_id)}/search-now`);
export const grabHeld = (w: Pick<Want, 'source_system' | 'source_id'>) =>
	post<{ download_id: string }>(
		`/api/v1/watch/${enc(w.source_system)}/${enc(w.source_id)}/grab-held`
	);

/** Dry run against recent releases, or one release name; returns the search log session to open. */
export const scoreForWant = (id: string, release?: string) =>
	post<{ session_id: string }>(
		`/api/v1/admin/watch/${id}/test`,
		release ? { release_string: release } : {}
	);

export const unblockRelease = (id: string, key: string) =>
	post<void>(`/api/v1/watch/${id}/unblock`, { key });

export const listMatches = (
	q: {
		watch_pattern_id?: string;
		cursor?: string;
		limit?: number;
		action?: string;
		rejected?: boolean;
		search?: string;
	} = {}
) => get<MatchPage>('/api/v1/watch-matches', q);
export const rejectMatch = (id: string) => post<void>(`/api/v1/watch/matches/${id}/reject`);
export const rejectMatches = (ids: string[]) =>
	post<{ rejected: number }>('/api/v1/watch-matches/bulk-reject', { ids });
export const deleteMatches = (ids: string[]) =>
	post<{ deleted: number }>('/api/v1/watch-matches/bulk-delete', { ids });
