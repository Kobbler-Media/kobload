import type { Check, Tone as UiTone } from '@koblibs/ui';
import type { ConnectCheck, Pill, Tone } from '#lib/api/types.js';

// The API speaks api-contract.md's tones; @koblibs/ui has its own vocabulary.
const TONES: Record<Tone, UiTone> = {
	ok: 'ok',
	warn: 'warn',
	err: 'bad',
	live: 'busy',
	neutral: 'quiet'
};

export function toTone(tone: Tone): UiTone {
	return TONES[tone] ?? 'quiet';
}

/** An API pill as StatusPill props: `<StatusPill {...pill(item.pill)} />`. */
export function pill(p: Pill): { label: string; tone: UiTone } {
	return { label: p.label, tone: toTone(p.tone) };
}

/** POST /connect/check ticks as CheckList items. */
export function ticks(check: Pick<ConnectCheck, 'ticks'>): Check[] {
	return check.ticks.map((t) => ({ state: t.ok ? 'ok' : 'err', title: t.title, body: t.body }));
}
