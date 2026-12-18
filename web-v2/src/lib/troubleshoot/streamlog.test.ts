import { describe, expect, it } from 'vitest';
import type { StreamAttempt, StreamGroup, StreamOption, StreamSearch } from '#lib/api/streamlog.js';
import {
	applyEvent,
	attemptPill,
	availability,
	elapsed,
	isFor,
	optionOf,
	optionScore
} from './streamlog.js';

const att = (o: Partial<StreamAttempt>): StreamAttempt => ({
	id: 'a1',
	provider_id: 'p',
	provider_name: 'Real-Debrid',
	search_id: 's1',
	origin: 'play',
	release_key: 'ABC',
	file_id: 1,
	release_title: 'Dune.2021.1080p',
	file_name: null,
	status: 'ready',
	cached: true,
	progress: null,
	speed: null,
	torrent_id: null,
	error: null,
	created_at: '2026-12-17T20:00:00Z',
	updated_at: '2026-12-17T20:00:04Z',
	ready_at: null,
	...o
});
const opt = (o: Partial<StreamOption>): StreamOption => ({
	rank: 1,
	release_key: 'abc',
	file_id: null,
	release_title: 'Dune.2021.1080p',
	size: 1,
	indexer: 'Torrentio',
	source_type: 'torrent',
	group: null,
	availability: 'ready',
	total_score: 90,
	why: [],
	...o
});
const search: StreamSearch = {
	id: 's1',
	title: 'Dune',
	options: [opt({})],
	created_at: '2026-12-17T20:00:00Z'
};

describe('isFor', () => {
	it.each([
		[att({}), opt({}), true],
		[att({ release_title: null }), opt({ file_id: 2 }), false],
		[att({ release_key: 'zzz' }), opt({}), true],
		[att({ release_key: 'zzz', release_title: 'Other' }), opt({}), false]
	])('%#', (a, o, want) => expect(isFor(a, o)).toBe(want));
	it('optionOf finds the option', () => expect(optionOf(search.options, att({}))?.rank).toBe(1));
});

it('labels', () => {
	expect(availability('ready')).toEqual({ label: 'Cached here', tone: 'ok' });
	expect(availability(null)).toBeUndefined();
	expect(attemptPill('skipped')).toEqual({ label: 'Held back', tone: 'quiet' });
	expect(attemptPill('weird_one').label).toBe('weird one');
	expect(elapsed('2026-12-17T20:00:00Z', '2026-12-17T20:00:04Z')).toBe('4 s');
	expect(elapsed('2026-12-17T20:00:00Z', '2026-12-17T20:00:00.250Z')).toBe('250 ms');
});

describe('applyEvent', () => {
	const groups: StreamGroup[] = [{ id: 's1', search, attempts: [att({})] }];
	it('updates an attempt in place', () => {
		const r = applyEvent(groups, { type: 'updated', attempt: att({ status: 'played' }) }, false);
		expect(r.groups[0].attempts[0].status).toBe('played');
		expect(r.touched).toBe('a1');
	});
	it('adds a new attempt to its search', () => {
		expect(
			applyEvent(
				groups,
				{ type: 'created', attempt: att({ id: 'a2' }) },
				false
			).groups[0].attempts.map((a) => a.id)
		).toEqual(['a2', 'a1']);
	});
	it('asks for a reload when its search is not on screen', () => {
		expect(
			applyEvent(groups, { type: 'created', attempt: att({ id: 'a3', search_id: 'gone' }) }, false)
				.reload
		).toBe(true);
	});
	it('lone attempts become their own group', () => {
		expect(
			applyEvent(groups, { type: 'created', attempt: att({ id: 'a4', search_id: null }) }, false)
				.groups[0].id
		).toBe('a4');
	});
	it('new searches go on top, not while filtered', () => {
		const s2 = { ...search, id: 's2' };
		expect(applyEvent(groups, { type: 'search', search: s2 }, false).groups[0].id).toBe('s2');
		expect(applyEvent(groups, { type: 'search', search: s2 }, true).groups).toBe(groups);
	});
	it('ignores the snapshot', () =>
		expect(applyEvent(groups, { type: 'snapshot', attempts: [] }, false).groups).toBe(groups));
});

describe('optionScore', () => {
	it.each([
		[0, 0],
		[1, 50],
		[1.84, 92],
		[2.5, 100],
		[-1, 0]
	])('%s', (raw, want) => expect(optionScore(raw)).toBe(want));
});
