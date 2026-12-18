import { describe, expect, it } from 'vitest';
import type { SessionListItem } from '#lib/api/logs.js';
import {
	clearScope,
	formatMs,
	matchesOutcome,
	matchesText,
	outcomePill,
	sessionSummary,
	sessionTitle,
	triggersFor
} from './sessions.js';

const base: SessionListItem = {
	id: 's1',
	trigger_type: 'want',
	watch_pattern_id: 'p1',
	indexer_source_id: null,
	is_test: false,
	outcome: 'downloaded',
	download_id: null,
	releases_evaluated: 14,
	search_queries: ['Clayface 2026'],
	error_message: null,
	started_at: '2026-12-17T20:22:00Z',
	finished_at: '2026-12-17T20:22:02Z',
	duration_ms: 1900,
	created_at: '2026-12-17T20:22:00Z',
	pattern_name: 'clayface',
	source_name: null,
	pattern_metadata: { title: 'Clayface (2026)' }
};
const s = (o: Partial<SessionListItem>) => ({ ...base, ...o });

describe('triggersFor', () => {
	it.each([
		['kobbler', ['want']],
		['tests', ['test']],
		['you', ['immediate_search', 'manual']]
	] as const)('%s', (reason, want) => expect(triggersFor(reason)).toEqual(want));
	it('any names every known trigger', () => {
		expect(triggersFor('any')).toEqual(
			expect.arrayContaining([
				'want',
				'backlog_search',
				'feed_sync',
				'debrid_search',
				'test',
				'manual'
			])
		);
	});
});

describe('matchesOutcome', () => {
	it.each([
		['downloaded', null, 'grabbed', true],
		['held', null, 'grabbed', true],
		['no_match', null, 'nothing', true],
		['skipped', null, 'nothing', true],
		['downloaded', null, 'nothing', false],
		['error', null, 'errors', true],
		[null, 'timed out', 'errors', true],
		[null, null, 'all', true]
	] as const)('%s / %s in %s is %s', (outcome, err, f, want) => {
		expect(matchesOutcome({ outcome, error_message: err }, f)).toBe(want);
	});
});

describe('outcomePill', () => {
	it.each([
		[s({}), 'Grabbed', 'ok'],
		[s({ outcome: 'error' }), 'Error', 'bad'],
		[s({ outcome: 'held' }), 'Held for you', 'warn'],
		[s({ outcome: null, is_test: true }), 'Test', 'quiet'],
		[s({ outcome: null, finished_at: null }), 'Still going', 'busy']
	])('%#', (item, label, tone) => expect(outcomePill(item)).toEqual({ label, tone }));
});

describe('sessionTitle', () => {
	it.each([
		[s({}), 'Clayface (2026)'],
		[s({ pattern_metadata: { title: 'Dune', author: 'Frank Herbert' } }), 'Dune, Frank Herbert'],
		[s({ pattern_metadata: null }), 'clayface'],
		[
			s({
				pattern_metadata: null,
				pattern_name: null,
				trigger_type: 'feed_sync',
				source_name: 'NZBgeek'
			}),
			'NZBgeek feed'
		],
		[s({ pattern_metadata: null, pattern_name: null, source_name: null }), 'Clayface 2026'],
		[
			s({ pattern_metadata: null, pattern_name: null, source_name: null, search_queries: null }),
			'A search'
		]
	])('%#', (item, want) => expect(sessionTitle(item)).toBe(want));
});

describe('sessionSummary', () => {
	it.each([
		[s({}), '14 releases · looked for "Clayface 2026"'],
		[s({ releases_evaluated: 1, search_queries: [] }), '1 release'],
		[s({ error_message: 'NZBFinder timed out' }), '14 releases · NZBFinder timed out'],
		[
			s({ trigger_type: 'feed_sync', releases_evaluated: 100, search_queries: null }),
			'100 new releases'
		]
	])('%#', (item, want) => expect(sessionSummary(item)).toBe(want));
});

describe('formatMs', () => {
	it.each([
		[null, ''],
		[300, '300 ms'],
		[1900, '1.9 s'],
		[15000, '15 s'],
		[75_000, '1m 15s']
	])('%s', (ms, want) => expect(formatMs(ms)).toBe(want));
});

it('matchesText looks at the title and the queries', () => {
	expect(matchesText(base, 'clay')).toBe(true);
	expect(matchesText(base, '2026')).toBe(true);
	expect(matchesText(base, 'dune')).toBe(false);
	expect(matchesText(base, ' ')).toBe(true);
});

describe('clearScope', () => {
	it('names the want when filtered to one', () =>
		expect(clearScope({ reason: 'any', want: 'p1' })).toMatch(/for this want/));
	it('names the reason', () => expect(clearScope({ reason: 'scheduled' })).toMatch(/"Scheduled"/));
	it('says everything for any', () =>
		expect(clearScope({ reason: 'any' })).toMatch(/every logged search/));
	it('feeds stay apart from searches', () =>
		expect(clearScope({ reason: 'feeds', feeds: true })).toMatch(/search log stays/));
});
