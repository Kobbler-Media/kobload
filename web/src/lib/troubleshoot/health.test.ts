import { expect, it } from 'vitest';
import type { HealthCheck } from '#lib/api/types.js';
import { healthLine, sortChecks } from './health.js';

const check = (tone: HealthCheck['tone'], title = tone): HealthCheck => ({
	area: 'sources',
	tone,
	title,
	body: ''
});
const health = (checks: HealthCheck[]) => ({ checked_at: '2026-12-18T00:00:00Z', checks });

it('puts problems first', () =>
	expect(
		sortChecks([check('ok'), check('warn'), check('err'), check('neutral')]).map((c) => c.tone)
	).toEqual(['err', 'warn', 'neutral', 'ok']));

it.each<[HealthCheck['tone'][], string]>([
	[['err', 'err', 'warn'], '2 things need fixing.'],
	[['err'], '1 thing needs fixing.'],
	[['warn', 'ok'], '1 thing to look at.'],
	[['ok', 'ok'], 'Everything checked out.']
])('%j says %s', (tones, want) =>
	expect(healthLine(health(tones.map((t) => check(t))))).toBe(want)
);
