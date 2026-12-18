import { formatBytes, type Bar } from '@koblibs/ui';
import type { Overview, SpeedRange } from '#lib/api/types.js';

/** "Thursday 18 December". */
export const dateLine = (now: Date) =>
	now.toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long' });

const dayName = (iso: string) =>
	new Date(iso + 'T12:00:00').toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });

/** Downloads per day, with what the usenet engine streamed stacked on top. */
export function dayBars(days: Overview['days']): Bar[] {
	return days.map((d) => ({
		label: String(new Date(d.date + 'T12:00:00').getDate()),
		value: d.bytes,
		stack: d.streamed,
		marker: d.failed ? 'bad' : undefined,
		title: `${dayName(d.date)}: ${formatBytes(d.bytes)}, ${d.finished} finished${d.failed ? `, ${d.failed} failed` : ''}${d.streamed ? `, ${formatBytes(d.streamed)} streamed` : ''}`
	}));
}

export function dayTotals(days: Overview['days']): string {
	const bytes = days.reduce((n, d) => n + d.bytes, 0);
	const streamed = days.reduce((n, d) => n + d.streamed, 0);
	const finished = days.reduce((n, d) => n + d.finished, 0);
	const failed = days.reduce((n, d) => n + d.failed, 0);
	return `${formatBytes(bytes)} · ${finished} finished · ${failed} failed${streamed ? ` · ${formatBytes(streamed)} streamed` : ''}`;
}

/** Labels at the ends and quarters of the speed curve. */
export function speedLabels(range: SpeedRange, now: Date): string[] {
	if (range === 'today') return ['00:00', '06:00', '12:00', '18:00', 'now'];
	const days = range === '7d' ? 7 : 30;
	const at = (back: number) =>
		new Date(now.getTime() - back * 86_400_000).toLocaleDateString('en-GB', {
			day: 'numeric',
			month: 'short'
		});
	return [at(days), at((days * 3) / 4), at(days / 2), at(days / 4), 'now'];
}

/** "41 min", "3 h 20 min". */
export function minutes(n: number): { value: string; unit: string } {
	if (n < 60) return { value: String(n), unit: 'min' };
	const h = Math.floor(n / 60);
	return { value: `${h} h ${n % 60}`, unit: 'min' };
}

/** The footer under Right now: today's finished and failed count. */
export function todayLine(days: Overview['days'], today: string): string {
	const d = days.find((x) => x.date === today);
	if (!d || (!d.finished && !d.failed)) return 'Nothing finished yet today.';
	return `Earlier today: ${d.finished} finished, ${d.failed ? `${d.failed} failed` : 'none failed'}.`;
}

export type RecentGroup = { label: string; items: Overview['recent'] };

export function recentGroups(
	recent: Overview['recent'],
	label: (iso: string) => string
): RecentGroup[] {
	const out: RecentGroup[] = [];
	for (const r of recent) {
		const l = label(r.at);
		const last = out.at(-1);
		if (last?.label === l) last.items.push(r);
		else out.push({ label: l, items: [r] });
	}
	return out;
}
