import type { HealthCheck, Health } from '#lib/api/types.js';

const RANK: Record<string, number> = { err: 0, warn: 1, live: 2, neutral: 3, ok: 4 };

/** Problems first, then what's fine. */
export const sortChecks = (checks: HealthCheck[]) =>
	[...checks].sort((a, b) => (RANK[a.tone] ?? 3) - (RANK[b.tone] ?? 3));

export function healthLine(h: Health): string {
	const bad = h.checks.filter((c) => c.tone === 'err').length;
	const warn = h.checks.filter((c) => c.tone === 'warn').length;
	if (bad) return `${bad} thing${bad === 1 ? '' : 's'} need${bad === 1 ? 's' : ''} fixing.`;
	if (warn) return `${warn} thing${warn === 1 ? '' : 's'} to look at.`;
	return 'Everything checked out.';
}
