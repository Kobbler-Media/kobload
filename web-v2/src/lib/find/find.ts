import type { ReleaseResult } from '#lib/api/search.js';
import type { ParsedMedia } from '#lib/api/tools.js';
import type { GrabRequest } from '#lib/api/downloads.js';
import type { Want } from '#lib/api/wanted.js';

/** Media type keys the search filters by (media_types.key). */
export const FIND_KINDS = [
	{ value: '', label: 'Any kind' },
	{ value: 'tv', label: 'Shows' },
	{ value: 'movies', label: 'Movies' },
	{ value: 'sports', label: 'Sports' },
	{ value: 'ebooks', label: 'Books' },
	{ value: 'audiobooks', label: 'Audiobooks' }
];

export type Rules = { id: string; name: string; media_kind: string; is_default?: boolean };

/** Rules (quality profiles) only steer searches for these kinds, mirroring the API's quality_media_kind. */
export function rulesKind(mediaType: string): string | null {
	if (mediaType === 'tv' || mediaType === 'sports') return 'tv';
	if (mediaType === 'movies') return 'movie';
	return null;
}

export function rulesFor(all: Rules[], mediaType: string): Rules[] {
	const kind = rulesKind(mediaType);
	return kind ? all.filter((r) => r.media_kind === kind) : [];
}

const num = (v: unknown) => (typeof v === 'number' ? v : undefined);
const str = (v: unknown) => (typeof v === 'string' && v.trim() ? v : undefined);

/** The search request's media_want for a parsed query, carrying the chosen rules.
 *  Null when the query doesn't say enough to describe a want. */
export function buildWant(
	media: ParsedMedia,
	rulesId: string | null
): Record<string, unknown> | null {
	const quality_profile_id = rulesId;
	if (media.type === 'tv') {
		const show_name = str(media.show_name);
		const season = num(media.season);
		if (!show_name || season === undefined) return null;
		const episodes = Array.isArray(media.episodes) ? (media.episodes as number[]) : [];
		const year = num(media.year) ?? null;
		return episodes.length
			? {
					kind: 'tv_episode',
					show_name,
					season: String(season),
					episode: String(episodes[0]),
					year,
					quality_profile_id
				}
			: { kind: 'tv_season', show_name, season: String(season), year, quality_profile_id };
	}
	if (media.type === 'movie') {
		const title = str(media.title);
		return title
			? { kind: 'movie', title, year: num(media.year) ?? null, quality_profile_id }
			: null;
	}
	if (media.type === 'sport') {
		const league_name = str(media.league_name);
		const season = num(media.season) ?? num(media.year);
		if (!league_name || season === undefined) return null;
		return {
			kind: 'sport_event',
			league_name,
			season: String(season),
			round: num(media.round),
			location: str(media.location),
			session_type: str(media.session_type),
			event_title: str(media.event_title),
			quality_profile_id
		};
	}
	return null;
}

/** "Stick, season 2 episode 9": how the search understood the query. */
export function readAs(want: Record<string, unknown>): string {
	switch (want.kind) {
		case 'tv_episode':
			return `${want.show_name}, season ${want.season} episode ${want.episode}`;
		case 'tv_season':
			return `${want.show_name}, season ${want.season}`;
		case 'movie':
			return want.year ? `${want.title} (${want.year})` : String(want.title);
		case 'sport_event':
			return [
				want.league_name,
				want.season,
				want.round ? `round ${want.round}` : '',
				want.event_title ?? want.location ?? ''
			]
				.filter(Boolean)
				.join(' ');
		default:
			return '';
	}
}

/** The one score scale: 0 to 100. The search API still sends total_score on 0 to 2. */
export function score100(r: Pick<ReleaseResult, 'total_score' | 'match_score'>): number {
	const raw = r.total_score ?? (r.match_score ?? 0) * 2;
	return Math.round(Math.min(Math.max(raw / 2, 0), 1) * 100);
}

export function grabRequest(
	r: ReleaseResult,
	mediaType: string,
	rulesId: string | null,
	want: Want | null = null
): GrabRequest {
	const forWant = want && {
		callback_url: want.callback_url,
		metadata: { ...want.metadata, origin: 'manual-search', pattern_id: want.id },
		quality_profile_id: want.media_want?.quality_profile_id ?? null,
		media_kind: undefined
	};
	return {
		source: r.indexer,
		protocol: r.protocol,
		name: r.title,
		download_url: r.magnet_url || r.download_url || '',
		metadata: {},
		release: r as unknown as Record<string, unknown>,
		quality_profile_id: rulesId,
		media_kind: mediaType || undefined,
		...forWant
	};
}

export const canGrab = (r: ReleaseResult) => !!(r.magnet_url || r.download_url);
