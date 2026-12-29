import { describe, expect, it } from 'vitest';
import type { DownloadListItem } from '#lib/api/types.js';
import { match } from './fixtures.js';
import { clock } from '#lib/downloads/detail.js';
import { matchHow, matchMeta, matchScore, matchVerdict, wantDownloads } from './match.js';

const now = new Date('2026-12-18T00:00:00Z');

describe('matchVerdict', () => {
	it.each([
		[match(), 'Grabbed.', 'ok'],
		[
			match({ import_confirmed_at: '2026-12-17T12:00:00Z' }),
			'Grabbed. In Kobbler since 17 Dec.',
			'ok'
		],
		[match({ callback_error: 'timeout' }), "Grabbed, but Kobbler wasn't told: timeout", 'err'],
		[
			match({ rejected: true, rejected_reason: 'music, not the film' }),
			'Grabbed, then ruled out: music, not the film. Now blocked.',
			'warn'
		],
		[match({ rejected: true, download_id: null }), 'Ruled out. Now blocked.', 'warn'],
		[
			match({ held: true, hold_until: '2026-12-20T00:00:00Z', action: 'held' }),
			'Holding it until 20 Dec, in case your first choice of source has one.',
			'live'
		],
		[match({ action: 'notified' }), 'Told Kobbler about it; you grab it from there.', 'neutral'],
		[
			match({ held: true, hold_until: '2026-12-18T00:40:00Z', action: 'held' }),
			`Holding it until ${clock('2026-12-18T00:40:00Z')}, in case your first choice of source has one.`,
			'live'
		],
		[
			match({ action: 'skipped_active_download', download_id: null }),
			'Skipped: another copy was already on its way.',
			'neutral'
		],
		[match({ action: 'upgrade' }), 'Grabbed as an upgrade of the copy you had.', 'ok'],
		[match({ action: 'error', callback_error: 'no client' }), "Couldn't grab it: no client", 'err']
	])('%#', (m, text, tone) => expect(matchVerdict(m, now)).toEqual({ text, tone }));
});

describe('matchMeta and score', () => {
	it('reads site, size and date', () => {
		expect(matchMeta(match({ episode_key: 'S02E05' }), now)).toBe(
			'altHUB · 2.0 GB · 17 Dec · S02E05'
		);
		expect(matchScore(match())).toBe(71);
	});
});

describe('matchHow', () => {
	it.each([
		[
			{ quality_score: 0.65, matched_pattern: 'Stick S02E05' },
			'Quality 65 · matched "Stick S02E05"'
		],
		[{ quality_score: null, matched_pattern: 'manual' }, 'picked by hand'],
		[{}, '']
	])('%o', (m, text) => expect(matchHow(match(m))).toBe(text));
});

describe('wantDownloads', () => {
	it('one row per download, newest first, from the download when loaded', () => {
		const ms = [
			match({ id: 'a', download_id: 'd1', created_at: '2026-12-11T00:00:00Z', rejected: true }),
			match({ id: 'b', download_id: 'd2', created_at: '2026-12-17T00:00:00Z' }),
			match({ id: 'c', download_id: 'd2', created_at: '2026-12-16T00:00:00Z' }),
			match({ id: 'd', download_id: null })
		];
		const d2 = {
			id: 'd2',
			name: 'raw',
			title: '720p WEB',
			meta: 'In Kobbler · 2.0 GB',
			pill: { label: 'In Kobbler', tone: 'ok' },
			status: 'completed'
		} as DownloadListItem;
		expect(wantDownloads(ms, new Map([['d2', d2]]), now)).toEqual([
			{
				id: 'd2',
				title: '720p WEB',
				sub: 'In Kobbler · 2.0 GB',
				pill: { label: 'In Kobbler', tone: 'ok' }
			},
			{
				id: 'd1',
				title: 'Dune.Part.Three.2026.720p.WEB',
				sub: '11 Dec · Grabbed, then ruled out. Now blocked.'
			}
		]);
	});
});
