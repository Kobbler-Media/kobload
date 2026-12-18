import type { Kind, Pill, WantState } from '#lib/api/types.js';
import type { MediaWant, Want } from '#lib/api/wanted.js';
import { KIND_LABEL } from '#lib/ui/kind.js';
import { shortDate } from './format.js';

const str = (v: unknown): string =>
	typeof v === 'string' ? v : typeof v === 'number' ? String(v) : '';
const pad = (v: unknown) => str(v).padStart(2, '0');
const num = (v: unknown) => /^\d+$/.test(str(v));

const KINDS: Record<string, Kind> = {
	movie: 'movie',
	tv_episode: 'tv',
	tv_season: 'tv',
	sport_event: 'sport',
	sport_season: 'sport',
	book: 'book',
	comic: 'book',
	audiobook: 'audiobook',
	music: 'music',
	game: 'game',
	software: 'software'
};

export function wantKind(w: Pick<Want, 'kind' | 'media_want'>): Kind {
	return w.kind ?? KINDS[w.media_want?.kind ?? ''] ?? 'other';
}

/** Kind filter labels, plural. */
export const KIND_PLURAL: Record<Kind, string> = {
	movie: 'Movies',
	tv: 'Shows',
	sport: 'Sports',
	book: 'Books',
	audiobook: 'Audiobooks',
	music: 'Music',
	game: 'Games',
	software: 'Software',
	other: 'Other'
};

function season(mw: MediaWant): string {
	return num(mw.season) ? `Season ${Number(mw.season)}` : str(mw.season);
}

export function wantTitle(w: Pick<Want, 'title' | 'media_want' | 'metadata' | 'patterns'>): string {
	if (w.title) return w.title;
	const mw = w.media_want;
	if (mw) {
		const year = mw.year ? ` (${str(mw.year)})` : '';
		switch (mw.kind) {
			case 'movie':
			case 'game':
				return str(mw.title) + year;
			case 'tv_season':
			case 'tv_episode':
				return str(mw.show_name);
			case 'sport_event':
				return [
					str(mw.league_name) + (mw.season ? ` ${str(mw.season)}` : ''),
					str(mw.location) || str(mw.event_title)
				]
					.filter(Boolean)
					.join(', ');
			case 'sport_season':
				return `${str(mw.league_name)} ${str(mw.season)}`;
			case 'music':
				return mw.album ? `${str(mw.artist)}: ${str(mw.album)}` : str(mw.artist);
			case 'software':
				return [str(mw.name), str(mw.version)].filter(Boolean).join(' ');
			case 'comic':
				return str(mw.title) + (mw.issue != null ? ` #${str(mw.issue)}` : '');
			default:
				if (str(mw.title)) return str(mw.title);
		}
	}
	return str(w.metadata?.title) || w.patterns[0] || 'Untitled';
}

/** The line under the title: "Season 6 · have 4 of 10 episodes", "Book · Stephan Pastis". */
export function wantWhat(
	w: Pick<Want, 'what' | 'media_want' | 'episode_progress' | 'progress' | 'kind'>,
	rules?: string
): string {
	if (w.what) return w.what;
	const mw = w.media_want;
	const parts: string[] = [];
	const have =
		w.progress ??
		(w.episode_progress
			? { have: w.episode_progress.imported, total: w.episode_progress.total }
			: undefined);
	switch (mw?.kind) {
		case 'tv_season':
			parts.push(season(mw));
			break;
		case 'tv_episode':
			parts.push(
				num(mw.season) && num(mw.episode)
					? `S${pad(mw.season)}E${pad(mw.episode)}`
					: `${season(mw)}, ${str(mw.episode)}`
			);
			if (str(mw.episode_title)) parts.push(str(mw.episode_title));
			break;
		case 'sport_event':
			parts.push(str(mw.session_type) || str(mw.event_title) || 'Event');
			break;
		case 'sport_season':
			parts.push('Whole season');
			break;
		case 'book':
		case 'audiobook':
			parts.push(KIND_LABEL[wantKind(w)]);
			if (str(mw.author)) parts.push(str(mw.author));
			if (str(mw.narrator)) parts.push(`read by ${str(mw.narrator)}`);
			break;
		default:
			parts.push(KIND_LABEL[wantKind(w)]);
	}
	if (have) parts.push(`have ${have.have} of ${have.total} episodes`);
	if (rules) parts.push(`${rules} rules`);
	return parts.join(' · ');
}

const STATES: Record<string, WantState> = {
	searching: 'looking',
	held: 'looking',
	downloading: 'downloading',
	upgrading: 'improving',
	satisfied: 'have',
	paused: 'paused'
};

export function wantState(w: Pick<Want, 'state' | 'status' | 'enabled'>): WantState {
	if (w.state) return w.state;
	if (!w.enabled) return 'paused';
	return STATES[w.status] ?? 'looking';
}

export const STATE_LABEL: Record<WantState, string> = {
	looking: 'Looking',
	not_out: 'Not out yet',
	downloading: 'Downloading',
	improving: 'Have it, could improve',
	have: 'Have it',
	paused: 'Paused'
};

/** Filter labels; "Could improve" is shorter than the pill. */
export const STATE_FILTER: Record<WantState, string> = {
	...STATE_LABEL,
	improving: 'Could improve'
};

const STATE_TONE: Record<WantState, Pill['tone']> = {
	looking: 'neutral',
	not_out: 'neutral',
	downloading: 'live',
	improving: 'ok',
	have: 'ok',
	paused: 'warn'
};

export function wantPill(w: Pick<Want, 'pill' | 'state' | 'status' | 'enabled'>): Pill {
	if (w.pill) return w.pill;
	if (w.enabled && w.status === 'held') return { label: 'Waiting for you', tone: 'warn' };
	const s = wantState(w);
	return { label: STATE_LABEL[s], tone: STATE_TONE[s] };
}

/** A sentence of where the want stands; the server's once it sends one. */
export function wantSentence(w: Want, now = new Date()): string {
	if (w.state_sentence) return w.state_sentence;
	const ep = w.episode_progress;
	const s = wantState(w);
	if (s === 'paused') return "Paused. We aren't looking for this until you resume it.";
	if (w.status === 'held')
		return 'We found one that scored below your lowest score to grab. It is waiting for you.';
	if (s === 'downloading')
		return ep
			? `Have ${ep.imported} of ${ep.total} episodes. Downloading the next.`
			: 'Found a release. Downloading now.';
	if (s === 'improving') {
		const until = w.upgrade_until ? ` until ${shortDate(w.upgrade_until, now)}` : '';
		return `Have it. Watching for a better copy${until}.`;
	}
	if (s === 'have') return 'Have it. Not looking for anything better.';
	if (ep && ep.imported)
		return `Have ${ep.imported} of ${ep.total} episodes. Still looking for the rest.`;
	return 'Still looking.';
}

/** "The movie Dune: Part Three from 2026, using your Movies 1080p rules." plus how it grabs. */
export function lookSentence(w: Want, rules?: string): string {
	const mw = w.media_want;
	const kind = KIND_LABEL[wantKind(w)].toLowerCase();
	const year = mw?.year ? ` from ${str(mw.year)}` : '';
	const name = (year && str(mw?.title)) || wantTitle(w);
	const what =
		mw?.kind === 'tv_season' ? `${season(mw).toLowerCase()} of ${name}` : `the ${kind} ${name}`;
	const using = rules ? `, using your ${rules} rules` : '';
	const first = `We look for ${what}${year}${using}.`;
	const min = toScoreOf(w.min_score);
	const grab = w.auto_download
		? `We grab it automatically when something scores ${min ?? 'high enough'}${min != null ? ' or more' : ''}.`
		: 'We only tell Kobbler what we find; nothing is grabbed automatically.';
	const keep = w.upgrade_allowed ? ' After that we keep watching for a better copy.' : '';
	return `${first} ${grab}${keep}`;
}

const toScoreOf = (v: number | null) => (v == null ? null : toScore(v));

export type UpgradeWindow = { from: string; until: string; at: number };

/** Where today sits between getting it and the end of the upgrade window, 0..1. */
export function upgradeWindow(
	w: Pick<Want, 'upgrade_allowed' | 'upgrade_until'>,
	gotAt: string | undefined,
	now = new Date()
): UpgradeWindow | null {
	if (!w.upgrade_allowed || !w.upgrade_until || !gotAt) return null;
	const a = Date.parse(gotAt);
	const b = Date.parse(w.upgrade_until);
	if (!(b > a)) return null;
	return {
		from: gotAt,
		until: w.upgrade_until,
		at: Math.min(1, Math.max(0, (now.getTime() - a) / (b - a)))
	};
}

/** The search terms used when the want sets none (mirrors the API's search_terms_from_media_want). */
export function derivedTerms(mw: MediaWant | undefined): string[] {
	if (!mw) return [];
	const t = (k: string) => str(mw[k]);
	switch (mw.kind) {
		case 'movie':
			return [mw.year ? `${t('title')} ${t('year')}` : '', t('title')].filter(Boolean);
		case 'tv_episode':
			return [`${t('show_name')} S${pad(mw.season)}E${pad(mw.episode)}`];
		case 'tv_season':
			return [`${t('show_name')} S${pad(mw.season)}`];
		case 'book':
		case 'audiobook':
			return [t('isbn'), t('author') ? `${t('title')} ${t('author')}` : '', t('title')].filter(
				Boolean
			);
		case 'music':
			return [t('album') ? `${t('artist')} ${t('album')}` : '', t('artist')].filter(Boolean);
		case 'software':
			return [t('version') ? `${t('name')} ${t('version')}` : '', t('name')].filter(Boolean);
		case 'sport_event':
			return [t('league_name'), t('event_title')].filter(Boolean);
		case 'sport_season':
			return [`${t('league_name')} ${t('season')}`];
		default:
			return [t('title')].filter(Boolean);
	}
}

export type WantGroup = { key: string; label: string; kind: Kind; wants: Want[] };

function groupKey(w: Want): string {
	const mw = w.media_want;
	const series = str(w.metadata?.series);
	switch (mw?.kind) {
		case 'tv_season':
		case 'tv_episode':
			return `tv:${str(mw.show_name)}`;
		case 'sport_event':
		case 'sport_season':
			return `sport:${str(mw.league_name)}:${str(mw.season)}`;
		default:
			return series ? `${mw?.kind ?? 'x'}:series:${series}` : `one:${w.id}`;
	}
}

function groupLabel(w: Want): string {
	const mw = w.media_want;
	if (mw?.kind === 'tv_season' || mw?.kind === 'tv_episode') return str(mw.show_name);
	if (mw?.kind === 'sport_event' || mw?.kind === 'sport_season')
		return `${str(mw.league_name)} ${str(mw.season)}`;
	return str(w.metadata?.series) || wantTitle(w);
}

function order(w: Want): number {
	const idx = w.metadata?.series_index;
	if (typeof idx === 'number') return idx;
	const mw = w.media_want;
	if (mw && num(mw.season))
		return Number(mw.season) * 1000 + (num(mw.episode) ? Number(mw.episode) : 0);
	if (mw && typeof mw.round === 'number') return mw.round;
	return Date.parse(w.created_at);
}

/** v1's grouping: a show's episodes, a league's season and a series sit under one header;
 *  everything else is a group of one. Newest group first. */
export function groupWants(wants: Want[]): WantGroup[] {
	const map = new Map<string, WantGroup>();
	for (const w of wants) {
		const key = groupKey(w);
		const g = map.get(key);
		if (g) g.wants.push(w);
		else map.set(key, { key, label: groupLabel(w), kind: wantKind(w), wants: [w] });
	}
	const latest = (g: WantGroup) => Math.max(...g.wants.map((w) => Date.parse(w.created_at)));
	const groups = [...map.values()];
	for (const g of groups) g.wants.sort((a, b) => order(a) - order(b));
	return groups.sort((a, b) => latest(b) - latest(a));
}

/** "2 downloading · 1 looking" for a group header. */
export function groupSummary(wants: Want[]): string {
	const counts = new Map<WantState, number>();
	for (const w of wants) counts.set(wantState(w), (counts.get(wantState(w)) ?? 0) + 1);
	return [...counts].map(([s, n]) => `${n} ${STATE_FILTER[s].toLowerCase()}`).join(' · ');
}

export type WantFilter = {
	state: WantState | 'all';
	kind: Kind | 'all';
	search: string;
	source: string;
};

export function filterWants(wants: Want[], f: WantFilter): Want[] {
	const q = f.search.trim().toLowerCase();
	return wants.filter(
		(w) =>
			(f.state === 'all' || wantState(w) === f.state) &&
			(f.kind === 'all' || wantKind(w) === f.kind) &&
			(f.source === 'all' || w.source_system === f.source) &&
			(!q || `${wantTitle(w)} ${wantWhat(w)} ${w.patterns.join(' ')}`.toLowerCase().includes(q))
	);
}

/** Counts per value, for filter labels. */
export function countBy<T extends string>(wants: Want[], of: (w: Want) => T): Map<T, number> {
	const m = new Map<T, number>();
	for (const w of wants) m.set(of(w), (m.get(of(w)) ?? 0) + 1);
	return m;
}

/** Scores arrive as 0..1 from older endpoints and 0..100 from new ones; the UI shows 0..100. */
export function toScore(v: number | null | undefined): number {
	if (v == null || Number.isNaN(v)) return 0;
	return Math.round(v <= 1 ? v * 100 : v);
}

export const MATCH_MODES = [
	{ value: 'fuzzy', label: 'Close enough' },
	{ value: 'exact', label: 'Exactly' },
	{ value: 'contains', label: 'Contains' }
];

/** The quality_profile_id lives inside media_want, only for the kinds that carry rules. */
export function hasRules(mw: MediaWant | undefined): boolean {
	return (
		!!mw && ['movie', 'tv_episode', 'tv_season', 'sport_event', 'sport_season'].includes(mw.kind)
	);
}

/** Apply a live /watch/stream event to a list. */
export function applyWantEvent(
	list: Want[],
	e: { type: string; watch_pattern?: Want; id?: string }
): Want[] {
	if (e.type === 'deleted') return list.filter((w) => w.id !== e.id);
	const w = e.watch_pattern;
	if (!w) return list;
	if (e.type === 'created') return list.some((x) => x.id === w.id) ? list : [w, ...list];
	if (e.type === 'updated') return list.map((x) => (x.id === w.id ? w : x));
	return list;
}
