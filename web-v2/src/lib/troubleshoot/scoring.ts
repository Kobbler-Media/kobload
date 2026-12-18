import { formatBytes } from '@koblibs/ui';
import type { LoggedRelease, ProviderCall, SessionDetail } from '#lib/api/logs.js';

export const isRejected = (r: Pick<LoggedRelease, 'decision'>) => r.decision.startsWith('rejected');

export type Thing = 'film' | 'episode' | 'season' | 'match';

export function thingOf(s: Pick<SessionDetail, 'releases'>): Thing {
	for (const r of s.releases) {
		const st = r.structural_result;
		if (!st?.checked) continue;
		if (st.want_episode != null) return 'episode';
		if (st.want_season != null) return 'season';
		if (st.want_year != null) return 'film';
	}
	return 'match';
}

/** Best first, then the rest by score, ruled-out ones last. */
export function ranked(releases: LoggedRelease[]): LoggedRelease[] {
	const key = (r: LoggedRelease) => (r.is_best ? 2 : isRejected(r) ? 0 : 1);
	return [...releases].sort(
		(a, b) => key(b) - key(a) || (b.total_score ?? 0) - (a.total_score ?? 0)
	);
}

const GAINS: Record<string, string> = {
	match: 'Name matches what we want',
	tie_breakers: 'Tie-breakers: seeders, how fresh, exact episode',
	resolution_tier: 'Picture size your rules prefer',
	min_resolution_check: 'Below the smallest picture you allow',
	max_resolution_check: 'Above the largest picture you allow',
	preferred_source: 'A source you prefer',
	rejected_source: 'A source you ruled out',
	preferred_codec: 'Video format you prefer',
	preferred_audio: 'Sound you prefer',
	hardcoded_subs: 'Subtitles burned into the picture',
	remux_rejection: 'Untouched disc copy, which your rules skip',
	proper_repack: 'Repack, fixes an earlier bad copy',
	real: 'REAL, fixes an earlier bad copy',
	remux_bonus: 'Untouched disc copy',
	dolby_vision: 'Dolby Vision',
	hdr10plus: 'HDR10+',
	hdr10: 'HDR10',
	atmos_dtsx: 'Dolby Atmos or DTS:X sound',
	internal: "The group's own internal release",
	nuked: 'Withdrawn by its group',
	language: 'A language you want',
	rejected_language: 'A language you ruled out',
	rejected_term: 'Has a word you ruled out',
	trash_filter: 'TRaSH filter',
	trash_tier_bonus: 'From a group TRaSH rates well'
};

const LACKS: Record<string, string> = {
	resolution_tier: 'picture size your rules like less',
	preferred_source: 'not your preferred source',
	preferred_codec: 'not your preferred video format',
	preferred_audio: 'not your preferred sound',
	proper_repack: 'not a repack',
	real: 'not a REAL fix',
	remux_bonus: 'not a disc copy',
	dolby_vision: 'no Dolby Vision',
	hdr10plus: 'no HDR10+',
	hdr10: 'no HDR10',
	atmos_dtsx: 'no Atmos',
	internal: 'not an internal release',
	language: 'not in your language',
	trash_tier_bonus: 'a group TRaSH rates lower'
};

const parts = (r: LoggedRelease): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, v] of Object.entries(r.quality_score_breakdown ?? {}))
		if (typeof v === 'number' && k !== 'total') out[k] = v;
	return out;
};

export type Line = { label: string; points: number };

/** How the score was built, line by line, name match first and tie-breakers last. */
export function breakdownLines(r: LoggedRelease): Line[] {
	const order = (k: string) => (k === 'match' ? 0 : k === 'tie_breakers' ? 2 : 1);
	return [...r.score_parts]
		.sort((a, b) => order(a.key) - order(b.key))
		.map((p) => ({ label: GAINS[p.key] ?? humanize(p.key), points: p.points }));
}

function lowerThan(r: LoggedRelease, best: LoggedRelease | undefined): string[] {
	if (!best) return [];
	const mine = parts(r);
	const theirs = parts(best);
	const gaps = Object.keys(LACKS)
		.map((k) => ({ k, gap: (theirs[k] ?? 0) - (mine[k] ?? 0) }))
		.filter((g) => g.gap > 0)
		.sort((a, b) => b.gap - a.gap)
		.map((g) => LACKS[g.k]);
	if ((best.match_score ?? 0) - (r.match_score ?? 0) > 0.05) gaps.push('name matched less well');
	return gaps.slice(0, 2);
}

const humanize = (s: string) => s.replace(/_/g, ' ');
const pad = (n: number) => String(n).padStart(2, '0');

function rejectReason(r: LoggedRelease): string {
	const bd = r.quality_score_breakdown;
	const st = r.structural_result;
	switch (r.decision) {
		case 'rejected_quality': {
			const res = r.parsed_quality?.resolution;
			return `${bd?.rejected_reason ? humanize(bd.rejected_reason) : 'breaks your rules'}${res ? ` (${res})` : ''}.`;
		}
		case 'rejected_structural': {
			if (
				st?.want_episode != null &&
				st.parsed_episode != null &&
				st.want_episode !== st.parsed_episode
			)
				return `a different episode (E${pad(st.parsed_episode)}, wanted E${pad(st.want_episode)}).`;
			if (
				st?.want_season != null &&
				st.parsed_season != null &&
				st.want_season !== st.parsed_season
			)
				return `a different season (S${pad(st.parsed_season)}, wanted S${pad(st.want_season)}).`;
			if (st?.want_year != null && st.parsed_year != null && st.want_year !== st.parsed_year)
				return `a different year (${st.parsed_year}, wanted ${st.want_year}).`;
			return `${st?.reject_reason ? humanize(st.reject_reason) : 'not the one we want'}.`;
		}
		case 'rejected_match':
			return `a different title${r.match_percent != null ? ` (name matched ${r.match_percent}%)` : ''}.`;
		case 'rejected_trash':
			return `a TRaSH filter${bd?.rejected_reason ? ` (${bd.rejected_reason})` : ''}.`;
		case 'rejected_duplicate':
			return 'the same release seen twice.';
		case 'rejected_category':
			return 'listed in the wrong category.';
		case 'rejected_excluded':
			return 'on your never-take list.';
		case 'rejected_upgrade':
			return 'not better than what you have.';
		default:
			return `${humanize(r.decision.replace('rejected_', '')) || 'ruled out'}${r.decision_reason ? `: ${r.decision_reason}` : ''}.`;
	}
}

export type Decision = { lead: string; rest: string; tone: 'ok' | 'bad' | 'quiet' };

export function decision(
	r: LoggedRelease,
	best: LoggedRelease | undefined,
	thing: Thing,
	grabbed: boolean
): Decision {
	const right = thing === 'match' ? 'Good match.' : `Right ${thing}.`;
	if (r.is_best)
		return {
			lead: grabbed ? 'Grabbed.' : 'Best match.',
			rest: `Highest score, ${right.toLowerCase()}`,
			tone: 'ok'
		};
	if (isRejected(r)) return { lead: 'Ruled out:', rest: rejectReason(r), tone: 'bad' };
	const why = lowerThan(r, best);
	return {
		lead: '',
		rest: why.length ? `${right} Lower: ${why.join(', ')}.` : `${right} Scored lower.`,
		tone: 'quiet'
	};
}

const count = (n: number, word: string) => {
	const words = [
		'No',
		'One',
		'Two',
		'Three',
		'Four',
		'Five',
		'Six',
		'Seven',
		'Eight',
		'Nine',
		'Ten'
	];
	return `${words[n] ?? n} ${n === 1 ? word : word + 's'}`;
};

/** The one sentence at the top of "Why this one?". */
export function verdict(s: SessionDetail): string {
	if (s.error_message) return `The search went wrong: ${s.error_message}`;
	if (!s.releases.length) return 'No site had anything for this search.';
	const thing = thingOf(s);
	const order = ranked(s.releases);
	const best = order.findIndex((r) => r.is_best);
	const good = s.releases.filter((r) => !r.is_best && !isRejected(r)).length;
	const out = s.releases.filter(isRejected).length;
	const noun = thing === 'match' ? 'the right one' : `the right ${thing}`;
	const sentences: string[] = [];
	if (best >= 0) sentences.push(`Picked #${best + 1}.`);
	else sentences.push(good ? 'Nothing was good enough to pick.' : 'Nothing fit.');
	if (good)
		sentences.push(
			`${count(good, best >= 0 ? 'other' : 'release')} ${good === 1 ? 'was' : 'were'} ${noun} but scored lower.`
		);
	if (out)
		sentences.push(
			`${count(out, 'release').replace(/ releases?$/, '')} ${out === 1 ? "wasn't" : "weren't"} ${thing === 'match' ? 'a match' : `this ${thing}`} or broke your rules.`
		);
	return sentences.join(' ');
}

export type Check = { label: string; value: string; ok?: boolean };

/** "Is it the right film?": title, year, season, episode, unplaced words, language. */
export function rightChecks(r: LoggedRelease): Check[] {
	const st = r.structural_result;
	const ex = r.match_explanation;
	const out: Check[] = [];
	const title = st?.parsed_title ?? ex?.matched.find((m) => m.slot === 'title')?.value;
	if (title) out.push({ label: 'Title', value: title, ok: r.decision !== 'rejected_match' });
	const same = (a?: number | null, b?: number | null) =>
		a == null || b == null ? undefined : a === b;
	if (st?.parsed_year != null || st?.want_year != null)
		out.push({
			label: 'Year',
			value: String(st?.parsed_year ?? 'none'),
			ok: same(st?.parsed_year, st?.want_year)
		});
	if (st?.parsed_season != null || st?.want_season != null)
		out.push({
			label: 'Season',
			value: st?.parsed_season != null ? String(st.parsed_season) : 'none',
			ok: same(st?.parsed_season, st?.want_season)
		});
	if (st?.parsed_episode != null || st?.want_episode != null)
		out.push({
			label: 'Episode',
			value: st?.parsed_episode != null ? String(st.parsed_episode) : 'none',
			ok: same(st?.parsed_episode, st?.want_episode)
		});
	if (ex)
		out.push({
			label: "Words we couldn't place",
			value: ex.unexplained.length ? ex.unexplained.join(', ') : 'none',
			ok: ex.unexplained.length === 0
		});
	for (const c of ex?.contradictions ?? [])
		out.push({ label: `Clashes on ${humanize(c.slot)}`, value: c.value, ok: false });
	const lang = r.parsed_quality?.language;
	if (typeof lang === 'string' && lang)
		out.push({ label: 'Language', value: lang, ok: r.decision !== 'rejected_language' });
	return out;
}

const q = (r: LoggedRelease, k: string) => {
	const v = r.parsed_quality?.[k];
	return typeof v === 'string' && v ? v : undefined;
};
const flag = (r: LoggedRelease, ...keys: string[]) =>
	keys.some((k) => r.parsed_quality?.[k] === true);

export type CompareRow = { label: string; a: string; b: string; better?: 'a' | 'b' };

export function compareRows(a: LoggedRelease, b: LoggedRelease): CompareRow[] {
	const sa = a.score;
	const sb = b.score;
	const diff = (x?: string, y?: string) => (x ?? '') !== (y ?? '');
	const rows: CompareRow[] = [
		{
			label: 'Score',
			a: String(sa),
			b: String(sb),
			better: sa === sb ? undefined : sa > sb ? 'a' : 'b'
		}
	];
	const text = (label: string, k: string, gain: string) => {
		const x = q(a, k);
		const y = q(b, k);
		const pa = parts(a)[gain] ?? 0;
		const pb = parts(b)[gain] ?? 0;
		rows.push({
			label,
			a: x ?? 'none',
			b: y ?? 'none',
			better: diff(x, y) && pa !== pb ? (pa > pb ? 'a' : 'b') : undefined
		});
	};
	text('Picture', 'resolution', 'resolution_tier');
	text('Source', 'source', 'preferred_source');
	text('Video', 'codec', 'preferred_codec');
	text('Sound', 'audio', 'preferred_audio');
	const ga = q(a, 'release_group');
	const gb = q(b, 'release_group');
	rows.push({ label: 'Group', a: ga ?? 'none', b: gb ?? 'none' });
	const ra = flag(a, 'is_repack', 'is_proper');
	const rb = flag(b, 'is_repack', 'is_proper');
	rows.push({
		label: 'Repack',
		a: ra ? 'Yes' : 'No',
		b: rb ? 'Yes' : 'No',
		better: ra === rb ? undefined : ra ? 'a' : 'b'
	});
	rows.push({
		label: 'Size',
		a: a.release_size ? formatBytes(a.release_size) : 'unknown',
		b: b.release_size ? formatBytes(b.release_size) : 'unknown'
	});
	rows.push({ label: 'Site', a: a.indexer_name ?? 'unknown', b: b.indexer_name ?? 'unknown' });
	return rows;
}

const ID_NAMES: Record<string, string> = {
	tmdb: 'TMDB id',
	tmdbid: 'TMDB id',
	imdb: 'IMDb id',
	imdbid: 'IMDb id',
	tvdb: 'TVDB id',
	tvdbid: 'TVDB id',
	tvmaze: 'TVmaze id',
	tvmazeid: 'TVmaze id',
	rid: 'TVRage id'
};

export function searchedBy(c: Pick<ProviderCall, 'external_ids' | 'search_type'>): string {
	const ids =
		c.external_ids && typeof c.external_ids === 'object'
			? Object.entries(c.external_ids as Record<string, unknown>).filter(
					([, v]) => v !== null && v !== ''
				)
			: [];
	const names = [
		...new Set(
			ids.map(
				([k]) => ID_NAMES[k.toLowerCase().replace(/_id$/, '').replace(/_/g, '')] ?? `${humanize(k)}`
			)
		)
	];
	if (names.length) return `Searched by ${names.join(' and ')}`;
	if (c.search_type === 'rss') return 'Read its newest releases';
	return 'Searched by name';
}
