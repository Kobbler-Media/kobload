import { describe, expect, it } from 'vitest';
import type { Overview, UsenetStatus } from '#lib/api/types.js';
import { hasSeries, formatRate, fromOverview, fromUsenet } from './speed.js';

const overview = (o: Partial<Overview>) => ({ active: [], streams: [], ...o }) as Overview;

describe('fromOverview', () => {
	it('adds live download and stream speed', () => {
		const o = overview({
			active: [
				{ speed: { avg_bps: 1, live_bps: 100, spark: [] } },
				{ speed: { avg_bps: 1, spark: [] } }
			] as unknown as Overview['active'],
			streams: [{ title: 't', kind: 'movie', source: 'usenet', live_bps: 50 }]
		});
		expect(fromOverview(o)).toEqual({ bps: 150, paused: false });
	});
	it('reads paused', () => {
		expect(fromOverview(overview({ paused: { paused: true } }))).toEqual({ bps: 0, paused: true });
		expect(fromOverview(overview({}))).toEqual({ bps: 0, paused: false });
	});
});

describe('fromUsenet', () => {
	it.each([
		[{ engine: 'not_configured' }, { bps: 0, paused: false }],
		[{ engine: 'unavailable' }, { bps: 0, paused: false }],
		[
			{ engine: 'available', status: { activity: { kind: 'downloading' }, speed_bps: 71e6 } },
			{ bps: 71e6, paused: false }
		],
		[
			{ engine: 'available', status: { activity: { kind: 'idle' }, speed_bps: null } },
			{ bps: 0, paused: false }
		],
		[
			{ engine: 'available', status: { activity: { kind: 'paused_low_disk' }, speed_bps: 0 } },
			{ bps: 0, paused: true }
		],
		[
			{
				engine: 'available',
				status: { activity: { kind: 'provider_failing', host: 'h' }, speed_bps: 5 }
			},
			{ bps: 5, paused: false }
		]
	] as [UsenetStatus, object][])('%j', (s, want) => {
		expect(fromUsenet(s)).toEqual(want);
	});
});

describe('formatRate', () => {
	it.each([
		[0, '0 B/s'],
		[999, '999 B/s'],
		[1500, '1.5 KB/s'],
		[71_000_000, '71 MB/s'],
		[112_400_000, '112 MB/s'],
		[2_000_000_000, '2 GB/s']
	])('%i -> %s', (bps, want) => {
		expect(formatRate(bps)).toBe(want);
	});
});

it('hasSeries is false for a flat zero curve', () => {
	expect(hasSeries({ curve: [0, 0] })).toBe(false);
	expect(hasSeries({ curve: [0, 3] })).toBe(true);
});
