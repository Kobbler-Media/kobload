import { formatBytes } from '@koblibs/ui';
import type { StreamPlay } from '#lib/api/types.js';

const WEEK_MS = 7 * 86_400_000;

export type StreamStat = { value: string; label: string };

/** The four numbers over the list, from the plays loaded so far. */
export function streamStats(items: StreamPlay[], now: Date): StreamStat[] {
	const since = now.getTime() - WEEK_MS;
	const week = items.filter((s) => s.played_at.some((t) => new Date(t).getTime() >= since));
	const plays = week.reduce(
		(n, s) => n + s.played_at.filter((t) => new Date(t).getTime() >= since).length,
		0
	);
	const starts = week
		.map((s) => s.started_in_ms)
		.filter((ms): ms is number => typeof ms === 'number');
	const tried = week.filter((s) => s.options_tried !== undefined);
	const first = tried.filter((s) => s.options_tried === 1).length;
	const failed = week.filter((s) => s.outcome === 'failed').length;
	const out: StreamStat[] = [{ value: String(plays), label: 'played this week' }];
	if (starts.length)
		out.push({
			value: `${(starts.reduce((a, b) => a + b, 0) / starts.length / 1000).toFixed(1)} s`,
			label: 'average time to start'
		});
	if (tried.length) out.push({ value: `${first} of ${tried.length}`, label: 'started first try' });
	out.push({ value: String(failed), label: "couldn't play" });
	return out;
}

const hhmm = (iso: string) =>
	new Date(iso).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });

/** Under "Started in N s": when it played, or how often. */
export function playedLine(s: Pick<StreamPlay, 'plays' | 'played_at'>): string {
	if (s.plays === 2) return 'twice';
	if (s.plays > 2) return `${s.plays} plays`;
	return s.played_at.map(hhmm).join(' and ');
}

export const startedIn = (ms?: number) =>
	ms === undefined ? '' : `Started in ${Math.max(1, Math.round(ms / 1000))} s`;

/** One created or updated play from /streams/stream, folded into the loaded list. */
export function applyPlay(items: StreamPlay[], play: StreamPlay, created: boolean): StreamPlay[] {
	const at = items.findIndex((s) => s.id === play.id);
	if (at >= 0) return items.map((s, i) => (i === at ? play : s));
	return created ? [play, ...items] : items;
}

export function playFrom(data: unknown): { play: StreamPlay; created: boolean } | null {
	if (typeof data !== 'object' || data === null) return null;
	const d = data as { type?: string; play?: StreamPlay; item?: StreamPlay };
	const play = d.play ?? d.item;
	if (!play || (d.type !== 'created' && d.type !== 'updated')) return null;
	return { play, created: d.type === 'created' };
}

/** How fast the usenet engine served a play; '' for debrid plays, which nobody can measure. */
export function speedLine(s: Pick<StreamPlay, 'speed'>, rate: (bps: number) => string): string {
	return s.speed?.bytes ? `${rate(s.speed.avg_bps)} on average` : '';
}

export function speedStats(
	s: Pick<StreamPlay, 'speed'>,
	rate: (bps: number) => string
): StreamStat[] {
	if (!s.speed?.bytes) return [];
	return [
		{ value: rate(s.speed.avg_bps), label: 'on average' },
		{ value: rate(s.speed.peak_bps), label: 'at best' },
		{ value: formatBytes(s.speed.bytes), label: 'served' }
	];
}
