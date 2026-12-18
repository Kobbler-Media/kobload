import { describe, expect, it } from 'vitest';
import { dayBars, dayTotals, minutes, recentGroups, speedLabels, todayLine } from './home.js';

const days = [
	{ date: '2026-12-17', bytes: 2 * 1024 ** 3, streamed: 0, finished: 3, failed: 1 },
	{ date: '2026-12-18', bytes: 1024 ** 3, streamed: 0, finished: 2, failed: 0 }
];

describe('days', () => {
	it('makes one bar per day with a red marker on failures', () => {
		expect(dayBars(days)).toEqual([
			{
				label: '17',
				value: 2 * 1024 ** 3,
				stack: 0,
				marker: 'bad',
				title: '17 Dec: 2 GB, 3 finished, 1 failed'
			},
			{
				label: '18',
				value: 1024 ** 3,
				stack: 0,
				marker: undefined,
				title: '18 Dec: 1 GB, 2 finished'
			}
		]);
	});
	it('totals the fortnight', () => expect(dayTotals(days)).toBe('3 GB · 5 finished · 1 failed'));
	it('stacks what the engine streamed on the day and counts it in the totals', () => {
		const streamed = [{ ...days[1], streamed: 512 * 1024 ** 2 }];
		expect(dayBars(streamed)).toEqual([
			{
				label: '18',
				value: 1024 ** 3,
				stack: 512 * 1024 ** 2,
				marker: undefined,
				title: '18 Dec: 1 GB, 2 finished, 512 MB streamed'
			}
		]);
		expect(dayTotals(streamed)).toBe('1 GB · 2 finished · 0 failed · 512 MB streamed');
	});
	it.each([
		['2026-12-18', 'Earlier today: 2 finished, none failed.'],
		['2026-12-17', 'Earlier today: 3 finished, 1 failed.'],
		['2026-12-19', 'Nothing finished yet today.']
	])('today line for %s', (today, line) => expect(todayLine(days, today)).toBe(line));
});

describe('speedLabels', () => {
	it('uses the clock for today', () =>
		expect(speedLabels('today', new Date())).toEqual(['00:00', '06:00', '12:00', '18:00', 'now']));
	it('uses dates for a week', () =>
		expect(speedLabels('7d', new Date(2026, 11, 18, 12))).toEqual([
			'11 Dec',
			'13 Dec',
			'15 Dec',
			'16 Dec',
			'now'
		]));
});

describe('minutes', () => {
	it.each([
		[41, { value: '41', unit: 'min' }],
		[200, { value: '3 h 20', unit: 'min' }]
	])('%i', (n, want) => expect(minutes(n)).toEqual(want));
});

describe('recentGroups', () => {
	it('groups consecutive items by their label', () => {
		const r = (at: string) => ({ at, tone: 'ok' as const, text: at, sub: '', href: '/' });
		const g = recentGroups([r('a1'), r('a2'), r('b1')], (at) => at[0]);
		expect(g.map((x) => [x.label, x.items.length])).toEqual([
			['a', 2],
			['b', 1]
		]);
	});
});
