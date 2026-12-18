import { describe, expect, it } from 'vitest';
import type { StreamPlay } from '#lib/api/types.js';
import {
	applyPlay,
	playedLine,
	playFrom,
	speedLine,
	speedStats,
	startedIn,
	streamStats
} from './streams.js';

const now = new Date('2026-12-18T12:00:00Z');
const play = (o: Partial<StreamPlay>): StreamPlay => ({
	id: 'a',
	title: 'Nocturne · S01E09',
	kind: 'tv',
	source: 'Real-Debrid, already cached',
	plays: 1,
	played_at: ['2026-12-18T03:36:00Z'],
	outcome: 'played',
	pill: { label: 'Played', tone: 'ok' },
	...o
});

describe('streamStats', () => {
	it('counts this week only', () => {
		const items = [
			play({ id: '1', started_in_ms: 2000, options_tried: 1 }),
			play({
				id: '2',
				started_in_ms: 1000,
				options_tried: 1,
				plays: 2,
				played_at: ['2026-12-17T10:44:00Z', '2026-12-17T23:56:00Z']
			}),
			play({ id: '3', outcome: 'failed', options_tried: 5 }),
			play({ id: '4', played_at: ['2026-12-01T10:00:00Z'], started_in_ms: 99_000 })
		];
		expect(streamStats(items, now)).toEqual([
			{ value: '4', label: 'played this week' },
			{ value: '1.5 s', label: 'average time to start' },
			{ value: '2 of 3', label: 'started first try' },
			{ value: '1', label: "couldn't play" }
		]);
	});
	it('leaves out what it cannot know', () => {
		expect(streamStats([], now).map((s) => s.label)).toEqual(['played this week', "couldn't play"]);
	});
});

describe('playedLine and startedIn', () => {
	it.each([
		[{ plays: 2, played_at: [] }, 'twice'],
		[{ plays: 3, played_at: [] }, '3 plays']
	])('%o', (s, line) => expect(playedLine(s)).toBe(line));
	it('rounds up to a second', () => {
		expect(startedIn(400)).toBe('Started in 1 s');
		expect(startedIn(6200)).toBe('Started in 6 s');
		expect(startedIn(undefined)).toBe('');
	});
});

describe('live plays', () => {
	it('reads created and updated events', () => {
		expect(playFrom({ type: 'created', play: play({}) })?.created).toBe(true);
		expect(playFrom({ type: 'updated', item: play({}) })?.created).toBe(false);
		expect(playFrom({ type: 'other', play: play({}) })).toBeNull();
		expect(playFrom(null)).toBeNull();
	});
	it('replaces in place or adds on top', () => {
		const list = [play({ id: 'a' })];
		expect(applyPlay(list, play({ id: 'a', outcome: 'failed' }), false)[0].outcome).toBe('failed');
		expect(applyPlay(list, play({ id: 'b' }), true).map((s) => s.id)).toEqual(['b', 'a']);
		expect(applyPlay(list, play({ id: 'b' }), false)).toHaveLength(1);
	});
});

describe('speed', () => {
	const rate = (b: number) => `${b} B/s`;
	const served = play({ speed: { bytes: 2 * 1024 ** 3, avg_bps: 700, peak_bps: 1200 } });
	it('speedLine says how fast an engine play was served', () => {
		expect(speedLine(served, rate)).toBe('700 B/s on average');
		expect(speedLine(play({}), rate)).toBe('');
	});
	it('speedStats gives the detail numbers, none for a debrid play', () => {
		expect(speedStats(served, rate)).toEqual([
			{ value: '700 B/s', label: 'on average' },
			{ value: '1200 B/s', label: 'at best' },
			{ value: '2 GB', label: 'served' }
		]);
		expect(speedStats(play({}), rate)).toEqual([]);
	});
});
