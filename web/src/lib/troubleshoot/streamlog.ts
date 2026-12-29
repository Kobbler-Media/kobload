import type { Tone } from '@koblibs/ui';
import type {
	AttemptStreamEvent,
	StreamAttempt,
	StreamGroup,
	StreamOption
} from '#lib/api/streamlog.js';

const AVAILABILITY: Record<string, { label: string; tone: Tone }> = {
	ready: { label: 'Cached here', tone: 'ok' },
	likely: { label: 'Likely cached', tone: 'ok' },
	unknown: { label: 'Unknown', tone: 'quiet' },
	uncached: { label: 'Not cached', tone: 'quiet' }
};

// Stream search totals are match (0..1) + quality (about 0..1) + small tie-breakers, so 2 is a perfect score.
export const optionScore = (raw: number): number =>
	Math.max(0, Math.min(100, Math.round(raw * 50)));

export const availability = (a: string | null) =>
	a ? (AVAILABILITY[a] ?? { label: a, tone: 'quiet' as Tone }) : undefined;

const STATUS: Record<string, { label: string; tone: Tone }> = {
	resolving: { label: 'Resolving', tone: 'busy' },
	caching: { label: 'Caching', tone: 'busy' },
	ready: { label: 'Ready', tone: 'ok' },
	played: { label: 'Played', tone: 'ok' },
	uncached: { label: 'Not cached', tone: 'quiet' },
	refused: { label: 'Refused', tone: 'warn' },
	skipped: { label: 'Held back', tone: 'quiet' },
	failed: { label: 'Failed', tone: 'bad' },
	abandoned: { label: 'Abandoned', tone: 'warn' }
};

export const attemptPill = (status: string) =>
	STATUS[status] ?? { label: status.replace(/_/g, ' '), tone: 'quiet' as Tone };

const sameKey = (a: string | null, b: string | null) =>
	!!a && !!b && a.toLowerCase() === b.toLowerCase();

// Usenet options are listed by indexer reference and played by release key, so a title match stands in.
export const isFor = (a: StreamAttempt, o: StreamOption) =>
	(sameKey(a.release_key, o.release_key) &&
		(o.file_id === null || a.file_id === null || a.file_id === o.file_id)) ||
	(a.release_title !== null && a.release_title === o.release_title);

export const optionOf = (options: StreamOption[], a: StreamAttempt) =>
	options.find((o) => isFor(a, o));

export const groupTime = (g: StreamGroup) =>
	g.search?.created_at ?? g.attempts[0]?.created_at ?? '';

export const attemptTitle = (a: StreamAttempt) => a.release_title ?? a.file_name ?? a.release_key;

export function elapsed(from: string, to: string): string {
	const ms = new Date(to).getTime() - new Date(from).getTime();
	return ms < 1000 ? `${ms} ms` : `${(ms / 1000).toFixed(1).replace(/\.0$/, '')} s`;
}

export type Applied = { groups: StreamGroup[]; reload: boolean; touched?: string };

/** Folds one live event into the list. A play joining a search that isn't on screen asks for a reload. */
export function applyEvent(
	groups: StreamGroup[],
	ev: AttemptStreamEvent,
	filtered: boolean
): Applied {
	if (ev.type === 'search') {
		if (filtered || groups.some((g) => g.id === ev.search.id)) return { groups, reload: false };
		return {
			groups: [{ id: ev.search.id, search: ev.search, attempts: [] }, ...groups],
			reload: false
		};
	}
	if (ev.type !== 'created' && ev.type !== 'updated') return { groups, reload: false };
	const a = ev.attempt;
	const at = groups.findIndex((g) => g.attempts.some((x) => x.id === a.id));
	if (at >= 0) {
		return {
			groups: groups.map((g, i) =>
				i === at ? { ...g, attempts: g.attempts.map((x) => (x.id === a.id ? a : x)) } : g
			),
			reload: false,
			touched: a.id
		};
	}
	if (filtered) return { groups, reload: false };
	if (a.search_id) {
		const home = groups.findIndex((g) => g.id === a.search_id);
		if (home < 0) return { groups, reload: true };
		return {
			groups: groups.map((g, i) => (i === home ? { ...g, attempts: [a, ...g.attempts] } : g)),
			reload: false,
			touched: a.id
		};
	}
	return {
		groups: [{ id: a.id, search: null, attempts: [a] }, ...groups],
		reload: false,
		touched: a.id
	};
}

export const isStreamEvent = (d: unknown): d is AttemptStreamEvent =>
	typeof d === 'object' && d !== null && typeof (d as { type?: unknown }).type === 'string';
