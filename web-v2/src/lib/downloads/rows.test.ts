import { describe, expect, it } from 'vitest';
import type { DownloadListItem } from '#lib/api/types.js';
import {
	applyEvent,
	dayGroups,
	dayLabel,
	dayOf,
	duration,
	keep,
	rowMeta,
	rowPill
} from './rows.js';

const base: DownloadListItem = {
	id: 'a',
	name: 'Stick.S02E09.1080p',
	protocol: 'usenet',
	status: 'completed',
	progress: 1,
	created_at: '2026-12-18T10:00:00Z',
	updated_at: '2026-12-18T10:00:00Z',
	error: null
};
const dl = (o: Partial<DownloadListItem>): DownloadListItem => ({ ...base, ...o });
const now = new Date('2026-12-18T12:00:00');

describe('rowPill', () => {
	it.each([
		[{ status: 'downloading', progress: 0.736 }, 'Downloading 74%', 'live'],
		[{ status: 'queued' }, 'Next in line', 'neutral'],
		[{ status: 'completed', import_confirmed_at: '2026-12-18T10:01:00Z' }, 'In Kobbler', 'ok'],
		[{ status: 'completed', callback_error: 'timeout' }, "Kobbler didn't answer", 'warn'],
		[{ status: 'failed' }, 'Failed', 'err'],
		[{ status: 'some_new_state' }, 'some new state', 'neutral'],
		[
			{ status: 'failed', pill: { label: 'Turned down', tone: 'err' as const } },
			'Turned down',
			'err'
		]
	])('%o', (o, label, tone) => expect(rowPill(dl(o))).toEqual({ label, tone }));
});

describe('rowMeta', () => {
	it('uses the server line when there is one', () =>
		expect(rowMeta(dl({ meta: 'Episode · 1080p' }))).toBe('Episode · 1080p'));
	it('falls back to protocol, size and app', () =>
		expect(
			rowMeta(dl({ files_json: [{ size: 2 * 1024 ** 3 }], download_client_name: 'SAB' }))
		).toBe('Usenet · 2 GB · SAB'));
});

describe('keep', () => {
	it.each([
		[{ status: 'downloading' }, 'now', '', true],
		[{ status: 'completed' }, 'now', '', false],
		[{ status: 'failed' }, 'problems', '', true],
		[{ status: 'completed', callback_error: 'x' }, 'problems', '', true],
		[{ status: 'imported' }, 'finished', '', true],
		// An enriched API filters by view itself: trust it.
		[{ status: 'completed', pill: { label: 'In Kobbler', tone: 'ok' as const } }, 'now', '', true],
		[{ kind: 'movie' as const }, '', 'tv', false],
		[{ kind: 'tv' as const }, '', 'tv', true],
		[{}, '', 'tv', true]
	])('%o %s %s', (o, view, kind, want) =>
		expect(keep(dl(o), view as never, kind as never)).toBe(want)
	);
});

describe('dayOf', () => {
	it('uses the finish time, else when it was asked for', () => {
		expect(dayOf({ created_at: '2026-12-14T09:00:00', finished_at: '2026-12-15T09:00:00' })).toBe(
			'2026-12-15'
		);
		expect(dayOf({ created_at: '2026-12-14T09:00:00' })).toBe('2026-12-14');
	});
});

describe('duration', () => {
	it.each([
		[33_000, '33s'],
		[86_000, '1m 26s'],
		[7_440_000, '2h 4m']
	])('%i', (ms, s) => expect(duration(ms)).toBe(s));
});

describe('dayLabel and dayGroups', () => {
	it.each([
		['2026-12-18T09:00:00', 'Today'],
		['2026-12-17T23:00:00', 'Yesterday'],
		['2026-12-14T09:00:00', '14 Dec'],
		['2025-12-14T09:00:00', '14 Dec 2025']
	])('%s', (iso, label) => expect(dayLabel(iso, now)).toBe(label));

	it('puts active ones under Now and groups the rest by day', () => {
		const groups = dayGroups(
			[
				dl({ id: '1', status: 'downloading' }),
				dl({ id: '2', created_at: '2026-12-17T20:00:00' }),
				dl({ id: '3', created_at: '2026-12-17T06:00:00' }),
				dl({ id: '4', created_at: '2026-12-14T06:00:00', finished_at: '2026-12-15T06:00:00' })
			],
			now
		);
		expect(groups.map((g) => [g.label, g.items.map((i) => i.id)])).toEqual([
			['Now', ['1']],
			['Yesterday', ['2', '3']],
			['15 Dec', ['4']]
		]);
	});
});

describe('applyEvent', () => {
	const pass = (d: DownloadListItem) => d.status !== 'failed';
	it('updates a row in place', () => {
		expect(
			applyEvent([base], { type: 'updated', download: dl({ status: 'imported' }) }, pass)[0].status
		).toBe('imported');
	});
	it('adds new rows on top when they pass the filter', () => {
		expect(
			applyEvent([base], { type: 'created', download: dl({ id: 'b' }) }, pass).map((d) => d.id)
		).toEqual(['b', 'a']);
		expect(
			applyEvent([base], { type: 'created', download: dl({ id: 'b', status: 'failed' }) }, pass)
		).toHaveLength(1);
	});
	it('ignores updates for rows not loaded', () => {
		expect(applyEvent([base], { type: 'updated', download: dl({ id: 'z' }) }, pass)).toEqual([
			base
		]);
	});
	it('refreshes loaded rows from a snapshot without adding others', () => {
		const out = applyEvent(
			[base],
			{ type: 'snapshot', downloads: [dl({ status: 'imported' }), dl({ id: 'z' })] },
			pass
		);
		expect(out.map((d) => [d.id, d.status])).toEqual([['a', 'imported']]);
	});
});
