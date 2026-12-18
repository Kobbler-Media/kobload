import type { PauseState } from '#lib/api/types.js';

export type PauseChoice = '30m' | '1h' | 'morning' | 'resume';

export const PAUSE_CHOICES: { id: PauseChoice; label: string }[] = [
	{ id: '30m', label: 'For 30 minutes' },
	{ id: '1h', label: 'For 1 hour' },
	{ id: 'morning', label: 'Until tomorrow morning' },
	{ id: 'resume', label: 'Until I resume' }
];

const MORNING_HOUR = 8;

/** POST /downloads/pause body for a menu choice. "Tomorrow morning" is the next 08:00 local time. */
export function pauseBody(choice: PauseChoice, now: Date): { until?: string } {
	switch (choice) {
		case '30m':
			return { until: new Date(now.getTime() + 30 * 60_000).toISOString() };
		case '1h':
			return { until: new Date(now.getTime() + 60 * 60_000).toISOString() };
		case 'morning': {
			const m = new Date(now.getFullYear(), now.getMonth(), now.getDate(), MORNING_HOUR);
			if (m <= now) m.setDate(m.getDate() + 1);
			return { until: m.toISOString() };
		}
		case 'resume':
			return {};
	}
}

const hhmm = (d: Date) => d.toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });

/** "Downloads paused until 08:00", "... until tomorrow at 08:00", "... until you resume them". */
export function pausedTitle(p: Pick<PauseState, 'until'>, now: Date): string {
	if (!p.until) return 'Downloads paused until you resume them';
	const u = new Date(p.until);
	const sameDay = u.toDateString() === now.toDateString();
	const tomorrow =
		new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).toDateString() ===
		u.toDateString();
	if (sameDay) return `Downloads paused until ${hhmm(u)}`;
	if (tomorrow) return `Downloads paused until tomorrow at ${hhmm(u)}`;
	return `Downloads paused until ${u.toLocaleDateString('en-GB', { day: 'numeric', month: 'short' })} at ${hhmm(u)}`;
}

/** /overview leaves `paused` out when no pause is set. */
export const pauseFromOverview = (p: PauseState | undefined): PauseState => p ?? { paused: false };
