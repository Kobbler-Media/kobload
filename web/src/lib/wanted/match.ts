import type { DownloadListItem, Pill, Tone } from '#lib/api/types.js';
import { clock } from '#lib/downloads/detail.js';
import { rowMeta, rowPill, rowTitle } from '#lib/downloads/rows.js';
import type { WatchMatch } from '#lib/api/wanted.js';
import { shortDate } from './format.js';
import { toScore } from './want.js';

export type WantDownload = { id: string; title: string; sub: string; pill?: Pill };

/** One row per download a want produced, newest first, read from the download when we have it. */
export function wantDownloads(
	matches: WatchMatch[],
	details: Map<string, DownloadListItem>,
	now = new Date()
): WantDownload[] {
	const seen = new Set<string>();
	const out: WantDownload[] = [];
	for (const m of [...matches].sort(
		(a, b) => Date.parse(b.created_at) - Date.parse(a.created_at)
	)) {
		if (!m.download_id || seen.has(m.download_id)) continue;
		seen.add(m.download_id);
		const d = details.get(m.download_id);
		out.push(
			d
				? { id: d.id, title: rowTitle(d), sub: rowMeta(d), pill: rowPill(d) }
				: {
						id: m.download_id,
						title: m.release_title,
						sub: `${shortDate(m.created_at, now)} · ${matchVerdict(m, now).text}`
					}
		);
	}
	return out;
}

const holdEnd = (iso: string, now: Date) =>
	shortDate(iso, now) === shortDate(now.toISOString(), now) ? clock(iso) : shortDate(iso, now);

export type Verdict = { text: string; tone: Tone };

/** One sentence for what happened to a release we found for a want. */
export function matchVerdict(m: WatchMatch, now = new Date()): Verdict {
	if (m.rejected) {
		const why = m.rejected_reason ? `: ${m.rejected_reason}` : '';
		const grabbed = m.download_id ? 'Grabbed, then ruled out' : 'Ruled out';
		return { text: `${grabbed}${why}. Now blocked.`, tone: 'warn' };
	}
	if (m.held) {
		const until = m.hold_until ? ` until ${holdEnd(m.hold_until, now)}` : '';
		return {
			text: `Holding it${until}, in case your first choice of source has one.`,
			tone: 'live'
		};
	}
	switch (m.action) {
		case 'downloaded':
			if (m.callback_error)
				return { text: `Grabbed, but Kobbler wasn't told: ${m.callback_error}`, tone: 'err' };
			if (m.import_confirmed_at)
				return {
					text: `Grabbed. In Kobbler since ${shortDate(m.import_confirmed_at, now)}.`,
					tone: 'ok'
				};
			return { text: 'Grabbed.', tone: 'ok' };
		case 'notified':
			return { text: 'Told Kobbler about it; you grab it from there.', tone: 'neutral' };
		case 'held':
		case 'superseded':
			return { text: 'Held, then a better one was taken.', tone: 'neutral' };
		case 'skipped_active_download':
			return { text: 'Skipped: another copy was already on its way.', tone: 'neutral' };
		case 'skipped_already_imported':
			return { text: 'Skipped: Kobbler already had it.', tone: 'neutral' };
		case 'replaced':
			return { text: 'Grabbed, and later swapped for a better copy.', tone: 'neutral' };
		case 'upgrade':
			return { text: 'Grabbed as an upgrade of the copy you had.', tone: 'ok' };
		case 'skipped':
			return { text: 'Skipped.', tone: 'neutral' };
		case 'error':
			return {
				text: m.callback_error ? `Couldn't grab it: ${m.callback_error}` : "Couldn't grab it.",
				tone: 'err'
			};
		default:
			return {
				text: m.action ? `${m.action[0].toUpperCase()}${m.action.slice(1)}.` : 'Seen.',
				tone: 'neutral'
			};
	}
}

export const MATCH_FILTERS = [
	{ value: 'all', label: 'Everything', query: {} },
	{ value: 'grabbed', label: 'Grabbed', query: { action: 'downloaded' } },
	{ value: 'upgrade', label: 'Upgrades', query: { action: 'upgrade' } },
	{ value: 'held', label: 'Held', query: { action: 'held' } },
	{ value: 'notified', label: 'Told Kobbler', query: { action: 'notified' } },
	{ value: 'error', label: "Couldn't grab", query: { action: 'error' } },
	{ value: 'skipped', label: 'Skipped', query: { action: 'skipped' } },
	{ value: 'ruled_out', label: 'Ruled out', query: { rejected: true } }
] as const satisfies readonly {
	value: string;
	label: string;
	query: { action?: string; rejected?: boolean };
}[];
export type MatchFilter = (typeof MATCH_FILTERS)[number]['value'];

const BY_HAND = ['manual', 'review'];

/** "Quality 65 · matched "Stick S02E05"": how it scored beyond the match itself. */
export function matchHow(m: WatchMatch): string {
	const term = m.matched_pattern;
	return [
		m.quality_score != null ? `Quality ${toScore(m.quality_score)}` : '',
		term && BY_HAND.includes(term) ? 'picked by hand' : term ? `matched "${term}"` : ''
	]
		.filter(Boolean)
		.join(' · ');
}

export const matchScore = (m: WatchMatch) => toScore(m.match_score);

/** "altHUB · 2.0 GB · 17 Dec · S02E05" from what the source sent. */
export function matchMeta(m: WatchMatch, now = new Date()): string {
	const d = m.release_data ?? {};
	const indexer = typeof d.indexer === 'string' ? d.indexer : '';
	const size = typeof d.size === 'number' && d.size > 0 ? d.size : 0;
	const gb =
		size >= 1024 ** 3
			? `${(size / 1024 ** 3).toFixed(1)} GB`
			: size
				? `${Math.round(size / 1024 ** 2)} MB`
				: '';
	return [indexer, gb, shortDate(m.created_at, now), m.episode_key ?? '']
		.filter(Boolean)
		.join(' · ');
}
