import { describe, expect, it } from 'vitest';
import { reviewItem } from './fixtures.js';
import {
	candidateRows,
	confirmFallback,
	grabSpans,
	reviewBody,
	reviewKind,
	reviewPill,
	reviewSub
} from './review.js';

const grab = {
	watch_match_id: 'm1',
	release_key: 'k1',
	title: 'MotoGP.2026.Round22.Spain.Valencia.Race.MOTOGPTV.WEB',
	match_score: 0.8,
	matched_pattern: null,
	explanation: {
		matched: [
			{ slot: 'event', value: 'Valencia' },
			{ slot: 'round', value: '22', alias: 'Round22' }
		],
		contradictions: [],
		unexplained: ['MOTOGPTV']
	},
	unexplained: ['Spain'],
	runner_up: null,
	suggested_alias: 'Spain'
};

describe('review cards', () => {
	const now = new Date('2026-12-18T00:00:00Z');

	it.each([
		[reviewItem(), 'Not sure', 'Grabbed 16 Nov', 'sport'],
		[
			reviewItem({ kind: 'missed' }, { due_at: '2026-12-07T00:00:00Z', media_kind: 'tv' }),
			'Not found in time',
			'Due 7 Dec · nothing grabbed',
			'tv'
		],
		[
			reviewItem({ kind: 'missed' }, { media_kind: 'misc' }),
			'Not found in time',
			'Past its date · nothing grabbed',
			'other'
		]
	])('%#', (item, label, sub, kind) => {
		expect(reviewPill(item).label).toBe(label);
		expect(reviewSub(item, now)).toBe(sub);
		expect(reviewKind(item)).toBe(kind);
	});

	it('asks about unplaced words, and names a runner-up', () => {
		expect(reviewBody(reviewItem({}, { grab }))).toMatch(/didn't match anything you asked for/);
		const other = reviewItem(
			{},
			{
				grab: {
					...grab,
					unexplained: [],
					runner_up: { watch_pattern_id: 'w2', want: 'Moto2 2026', match_score: 0.62 }
				}
			}
		);
		expect(reviewBody(other)).toBe(
			'We grabbed this, but it may not be the right one. Is it? It may be Moto2 2026 instead (62 out of 100).'
		);
	});

	it('marks matched and unplaced words in the grabbed name', () => {
		const spans = grabSpans(reviewItem({}, { grab }));
		expect(spans.filter((s) => s.state === 'matched').map((s) => s.text)).toEqual([
			'Round22',
			'Valencia'
		]);
		expect(spans.filter((s) => s.state === 'unplaced').map((s) => s.text)).toEqual(['Spain']);
	});

	it("uses the server's spans when it sends them", () => {
		const spans = [{ text: 'x', state: 'plain' as const }];
		expect(grabSpans(reviewItem({ spans }, { grab }))).toBe(spans);
	});

	it('lists candidates with size, site and likeness', () => {
		const item = reviewItem(
			{ kind: 'missed' },
			{
				candidates: [
					{
						release_key: 'a',
						title: 'Bobs.Burgers.S00E10',
						size: 290 * 1024 ** 2,
						published_at: null,
						indexer: 'altHUB',
						protocol: 'usenet',
						similarity: 0.68,
						explanation: null,
						suggested_alias: null
					}
				]
			}
		);
		expect(candidateRows(item)).toEqual([
			{ key: 'a', title: 'Bobs.Burgers.S00E10', note: '290 MB · altHUB · 68% alike', suggested: '' }
		]);
	});

	it.each([
		[reviewItem({}, { grab }), { scope: 'sport_want', alias: 'Spain' }],
		[reviewItem({}, { grab: { ...grab, unexplained: [] } }), null],
		[reviewItem({ scopes: [] }, { grab }), null],
		[reviewItem({}, { grab: { ...grab, suggested_alias: null } }), null]
	])('confirm fallback %#', (item, plan) => expect(confirmFallback(item)).toEqual(plan));
});
