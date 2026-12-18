import { describe, expect, it } from 'vitest';
import { pauseFromOverview, pauseBody, pausedTitle } from './pause.js';

const evening = new Date(2026, 11, 18, 21, 15);
const early = new Date(2026, 11, 18, 6, 0);

describe('pauseBody', () => {
	it.each([
		['30m', evening, { until: new Date(2026, 11, 18, 21, 45).toISOString() }],
		['1h', evening, { until: new Date(2026, 11, 18, 22, 15).toISOString() }],
		['morning', evening, { until: new Date(2026, 11, 19, 8, 0).toISOString() }],
		['morning', early, { until: new Date(2026, 11, 18, 8, 0).toISOString() }],
		['resume', evening, {}]
	] as const)('%s at %s', (choice, now, body) => expect(pauseBody(choice, now)).toEqual(body));
});

describe('pausedTitle', () => {
	it.each([
		[{ until: new Date(2026, 11, 18, 23, 0).toISOString() }, 'Downloads paused until 23:00'],
		[
			{ until: new Date(2026, 11, 19, 8, 0).toISOString() },
			'Downloads paused until tomorrow at 08:00'
		],
		[
			{ until: new Date(2026, 11, 22, 8, 0).toISOString() },
			'Downloads paused until 22 Dec at 08:00'
		],
		[{}, 'Downloads paused until you resume them']
	])('%o', (p, title) => expect(pausedTitle(p, evening)).toBe(title));
});

describe('the pause from /overview', () => {
	it.each([
		['no pause', undefined, { paused: false }],
		['until resumed', { paused: true }, { paused: true }],
		[
			'timed',
			{ paused: true, until: '2026-12-19T08:00:00Z' },
			{ paused: true, until: '2026-12-19T08:00:00Z' }
		]
	])('%s', (_, from, want) => expect(pauseFromOverview(from)).toEqual(want));
});
