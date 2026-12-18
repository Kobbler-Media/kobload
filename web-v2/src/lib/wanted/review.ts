import { splitRelease, type ReleaseSpan } from '@koblibs/ui';
import type { Kind, Pill } from '#lib/api/types.js';
import type { AliasScope, Explanation, ReviewItem } from '#lib/api/review.js';
import { shortDate } from './format.js';
import { toScore } from './want.js';

const KINDS: Record<string, Kind> = {
	tv: 'tv',
	sports: 'sport',
	movies: 'movie',
	ebooks: 'book',
	audiobooks: 'audiobook',
	music: 'music',
	games: 'game',
	software: 'software'
};

export const reviewKind = (item: ReviewItem): Kind => KINDS[item.detail.media_kind] ?? 'other';

export function reviewPill(item: ReviewItem): Pill {
	return item.kind === 'doubtful'
		? { label: 'Not sure', tone: 'warn' }
		: { label: 'Not found in time', tone: 'warn' };
}

export function reviewSub(item: ReviewItem, now = new Date()): string {
	if (item.kind === 'doubtful') return `Grabbed ${shortDate(item.created_at, now)}`;
	const due = item.detail.due_at ? `Due ${shortDate(item.detail.due_at, now)}` : 'Past its date';
	return `${due} · nothing grabbed`;
}

export function reviewBody(item: ReviewItem): string {
	if (item.kind === 'doubtful') {
		const g = item.detail.grab;
		const base = g?.unexplained.length
			? "We grabbed this, but part of its name didn't match anything you asked for. Is it the right one?"
			: 'We grabbed this, but it may not be the right one. Is it?';
		const other = g?.runner_up
			? ` It may be ${g.runner_up.want} instead (${toScore(g.runner_up.match_score)} out of 100).`
			: '';
		return base + other;
	}
	return item.detail.candidates.length
		? "Nothing matched well enough. These came closest. Pick one and we'll grab it, or say none of them."
		: 'Nothing turned up before its date.';
}

/** The words in a release name that matched the want: the text matched on, else the want's value. */
function matchedTerms(e: Explanation | null, pattern?: string | null): string[] {
	const terms = (e?.matched ?? []).map((m) => m.alias ?? m.value);
	if (pattern) terms.push(pattern);
	return terms;
}

/** The "Not sure" card's name, with matched words green and unplaced ones amber. */
export function grabSpans(item: ReviewItem): ReleaseSpan[] {
	if (item.spans) return item.spans;
	const g = item.detail.grab;
	if (!g) return [];
	const unplaced = g.unexplained.length ? g.unexplained : (g.explanation?.unexplained ?? []);
	return splitRelease(g.title, matchedTerms(g.explanation, g.matched_pattern), unplaced);
}

export type CandidateRow = { key: string; title: string; note: string; suggested: string };

const MB = 1024 ** 2;
function size(bytes: number): string {
	return bytes >= 1024 * MB
		? `${(bytes / (1024 * MB)).toFixed(1)} GB`
		: `${Math.round(bytes / MB)} MB`;
}

export function candidateRows(item: ReviewItem): CandidateRow[] {
	return item.detail.candidates.map((c) => ({
		key: c.release_key,
		title: c.title,
		note: [c.size ? size(c.size) : '', c.indexer, `${toScore(c.similarity)}% alike`]
			.filter(Boolean)
			.join(' · '),
		suggested: c.suggested_alias ?? ''
	}));
}

/** What "Yes, that's right" remembers when the API can't confirm in one go: the suggested
 *  name for the unplaced words, at the narrowest scope offered. */
export function confirmFallback(item: ReviewItem): { scope: AliasScope; alias: string } | null {
	const g = item.detail.grab;
	const scope = item.scopes[0]?.scope;
	if (!g || !g.unexplained.length || !g.suggested_alias || !scope) return null;
	return { scope, alias: g.suggested_alias };
}

export const SCOPE_NAME: Record<AliasScope, string> = {
	tv_show: 'Show',
	title: 'Title',
	sport_want: 'This event only',
	sport_league: 'League',
	sport_location: 'Location'
};
