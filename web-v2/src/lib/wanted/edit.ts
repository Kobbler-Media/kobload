import type { Want, WantUpdate } from '#lib/api/wanted.js';
import { hasRules, toScore } from './want.js';

/** The fields PUT /watch/{id} saves, as the form edits them (score 0..100, rules id or ''). */
export type WantDraft = {
	patterns: string[];
	match_mode: string;
	min: number;
	auto_download: boolean;
	rules: string;
	upgrade_allowed: boolean;
};

// v1's edit form started an unset threshold at 0.75; PUT needs a number.
const DEFAULT_MIN = 0.75;

export function toDraft(w: Want): WantDraft {
	return {
		patterns: [...w.patterns],
		match_mode: w.match_mode || 'fuzzy',
		min: toScore(w.min_score ?? DEFAULT_MIN),
		auto_download: w.auto_download,
		rules: (hasRules(w.media_want) && w.media_want?.quality_profile_id) || '',
		upgrade_allowed: w.upgrade_allowed
	};
}

export function isDirty(w: Want, d: WantDraft): boolean {
	return JSON.stringify(toDraft(w)) !== JSON.stringify(d);
}

/** A full PUT body: what the want has, with the draft's changes on top. */
export function toUpdate(w: Want, d: WantDraft): WantUpdate {
	const mw =
		w.media_want && hasRules(w.media_want)
			? { ...w.media_want, quality_profile_id: d.rules || null }
			: (w.media_want ?? null);
	return {
		source_system: w.source_system,
		source_id: w.source_id,
		callback_url: w.callback_url,
		patterns: d.patterns,
		media_want: mw,
		match_targets: w.match_targets,
		match_mode: d.match_mode,
		min_score: d.min / 100,
		media_type_id: w.media_type_id,
		auto_download: d.auto_download,
		metadata: w.metadata,
		enabled: w.enabled,
		upgrade_allowed: d.upgrade_allowed
	};
}

/** Which rules fit a want: the API's quality_media_kind. */
export function rulesKind(w: Want): string | null {
	const k = w.media_want?.kind;
	if (k === 'movie') return 'movie';
	if (k === 'tv_episode' || k === 'tv_season' || k === 'sport_event' || k === 'sport_season')
		return 'tv';
	return null;
}

export const INTERVALS = [
	{ value: '', label: 'Let kobload decide' },
	{ value: '1', label: 'Every hour' },
	{ value: '3', label: '3 hours' },
	{ value: '6', label: '6 hours' },
	{ value: '12', label: '12 hours' },
	{ value: '24', label: 'Daily' },
	{ value: '72', label: 'Every 3 days' },
	{ value: '168', label: 'Weekly' }
];

/** "2027-01-16" for a date input, in local time. */
export function dateInput(iso: string | null): string {
	if (!iso) return '';
	const d = new Date(iso);
	const p = (n: number) => String(n).padStart(2, '0');
	return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

/** End of that local day, as RFC 3339. */
export function fromDateInput(v: string): string | null {
	if (!v) return null;
	const [y, m, d] = v.split('-').map(Number);
	return new Date(y, m - 1, d, 23, 59, 59).toISOString();
}

/** Rows of what Kobbler sent: ids, dates and the rest of the want, in words. */
export function fromKobbler(w: Want): [string, string][] {
	const rows: [string, string][] = [['Asked by', `${w.source_system} · ${w.source_id}`]];
	const mw: Record<string, unknown> = w.media_want ?? {};
	const ids = (mw.identifiers ?? {}) as Record<string, unknown>;
	const NAMES: Record<string, string> = {
		tmdb_id: 'TMDB',
		imdb_id: 'IMDb',
		tvdb_id: 'TVDB',
		tvmaze_id: 'TVmaze',
		isbn10: 'ISBN-10',
		isbn13: 'ISBN-13',
		hardcover_id: 'Hardcover',
		goodreads_id: 'Goodreads',
		openlibrary_id: 'Open Library'
	};
	for (const [k, v] of Object.entries(ids))
		if (v != null && v !== '') rows.push([NAMES[k] ?? k, String(v)]);
	if (typeof mw.isbn === 'string' && mw.isbn) rows.push(['ISBN', mw.isbn]);
	for (const [k, v] of Object.entries(w.metadata ?? {})) {
		if (v == null || v === '') continue;
		rows.push([k.replace(/_/g, ' '), typeof v === 'object' ? JSON.stringify(v) : String(v)]);
	}
	rows.push(['Tells Kobbler at', w.callback_url]);
	return rows;
}
