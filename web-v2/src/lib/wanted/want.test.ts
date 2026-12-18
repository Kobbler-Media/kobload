import { describe, expect, it } from 'vitest';
import { want } from './fixtures.js';
import {
	applyWantEvent,
	derivedTerms,
	filterWants,
	groupWants,
	lookSentence,
	toScore,
	upgradeWindow,
	wantKind,
	wantPill,
	wantSentence,
	wantState,
	wantTitle,
	wantWhat
} from './want.js';

const tv = (season: string, episode?: string, over = {}) =>
	want({
		id: `${season}-${episode}`,
		media_want: { kind: episode ? 'tv_episode' : 'tv_season', show_name: 'Stick', season, episode },
		...over
	});

describe('wantTitle / wantWhat / wantKind', () => {
	it.each([
		[want(), 'Dune: Part Three (2026)', 'Movie', 'movie'],
		[tv('2'), 'Stick', 'Season 2', 'tv'],
		[tv('2', '8'), 'Stick', 'S02E08', 'tv'],
		[
			want({ media_want: { kind: 'book', title: 'Timmy Failure', author: 'Stephan Pastis' } }),
			'Timmy Failure',
			'Book · Stephan Pastis',
			'book'
		],
		[
			want({
				media_want: {
					kind: 'sport_event',
					league_name: 'MotoGP',
					season: '2026',
					location: 'Valencia',
					session_type: 'Race'
				}
			}),
			'MotoGP 2026, Valencia',
			'Race',
			'sport'
		],
		[want({ media_want: undefined, patterns: ['some thing'] }), 'some thing', 'Other', 'other'],
		[
			want({ title: 'Server title', what: 'Server what', kind: 'music' }),
			'Server title',
			'Server what',
			'music'
		]
	])('%#', (w, title, what, kind) => {
		expect(wantTitle(w)).toBe(title);
		expect(wantWhat(w)).toBe(what);
		expect(wantKind(w)).toBe(kind);
	});

	it('adds episode progress and rules', () => {
		expect(
			wantWhat(
				tv('6', undefined, { episode_progress: { total: 10, imported: 4, downloading: 0 } }),
				'TV 1080p'
			)
		).toBe('Season 6 · have 4 of 10 episodes · TV 1080p rules');
	});
});

describe('wantState and wantPill', () => {
	it.each([
		['searching', true, 'looking', 'Looking'],
		['held', true, 'looking', 'Waiting for you'],
		['downloading', true, 'downloading', 'Downloading'],
		['upgrading', true, 'improving', 'Have it, could improve'],
		['satisfied', true, 'have', 'Have it'],
		['searching', false, 'paused', 'Paused']
	])('%s enabled=%s', (status, enabled, state, label) => {
		const w = want({ status, enabled });
		expect(wantState(w)).toBe(state);
		expect(wantPill(w).label).toBe(label);
	});

	it("prefers the server's state and pill", () => {
		const w = want({ state: 'not_out', pill: { label: 'Not out yet', tone: 'neutral' } });
		expect(wantState(w)).toBe('not_out');
		expect(wantPill(w)).toEqual({ label: 'Not out yet', tone: 'neutral' });
	});
});

describe('wantSentence', () => {
	const now = new Date('2026-12-18T00:00:00Z');
	it.each([
		[want({ state_sentence: 'From the server.' }), 'From the server.'],
		[want({ enabled: false }), "Paused. We aren't looking for this until you resume it."],
		[
			want({ status: 'upgrading', upgrade_until: '2027-01-16T00:00:00Z' }),
			'Have it. Watching for a better copy until 16 Jan 2027.'
		],
		[
			tv('2', undefined, { episode_progress: { total: 10, imported: 8, downloading: 0 } }),
			'Have 8 of 10 episodes. Still looking for the rest.'
		],
		[want(), 'Still looking.']
	])('%#', (w, s) => expect(wantSentence(w, now)).toBe(s));
});

describe('groupWants', () => {
	it("puts a show's episodes under one header, in episode order, and leaves movies alone", () => {
		const groups = groupWants([tv('1', '3'), want({ id: 'm' }), tv('1', '1')]);
		expect(groups.map((g) => [g.label, g.wants.map((w) => w.id)])).toEqual([
			['Stick', ['1-1', '1-3']],
			['Dune: Part Three (2026)', ['m']]
		]);
	});
});

describe('filterWants', () => {
	const list = [
		want({ id: 'a' }),
		tv('1', '1', { status: 'downloading' }),
		want({ id: 'c', enabled: false, source_system: 'other' })
	];
	it.each([
		[{ state: 'all', kind: 'all', search: '', source: 'all' }, ['a', '1-1', 'c']],
		[{ state: 'downloading', kind: 'all', search: '', source: 'all' }, ['1-1']],
		[{ state: 'all', kind: 'tv', search: '', source: 'all' }, ['1-1']],
		[{ state: 'all', kind: 'all', search: 'STICK', source: 'all' }, ['1-1']],
		[{ state: 'all', kind: 'all', search: '', source: 'other' }, ['c']]
	] as const)('%o', (f, ids) => expect(filterWants(list, f).map((w) => w.id)).toEqual(ids));
});

describe('derivedTerms', () => {
	it.each([
		[{ kind: 'movie', title: 'Dune', year: 2026 }, ['Dune 2026', 'Dune']],
		[{ kind: 'tv_episode', show_name: 'Stick', season: '2', episode: '8' }, ['Stick S02E08']],
		[{ kind: 'book', title: 'T', author: 'A', isbn: '123' }, ['123', 'T A', 'T']]
	])('%o', (mw, terms) => expect(derivedTerms(mw)).toEqual(terms));
});

describe('toScore', () => {
	it.each([
		[0.705, 71],
		[1, 100],
		[71, 71],
		[null, 0]
	])('%s', (v, s) => expect(toScore(v)).toBe(s));
});

describe('lookSentence', () => {
	it('says what, which rules and how it grabs', () => {
		expect(lookSentence(want(), 'Movies 1080p')).toBe(
			'We look for the movie Dune: Part Three from 2026, using your Movies 1080p rules. We grab it automatically when something scores 70 or more. After that we keep watching for a better copy.'
		);
		expect(lookSentence(want({ auto_download: false, upgrade_allowed: false }))).toMatch(
			/nothing is grabbed automatically\.$/
		);
	});
});

describe('upgradeWindow', () => {
	const now = new Date('2026-12-21T00:00:00Z');
	it('places today between getting it and the end', () => {
		const w = want({ upgrade_until: '2026-12-27T00:00:00Z' });
		expect(upgradeWindow(w, '2026-12-15T00:00:00Z', now)?.at).toBeCloseTo(0.5);
	});
	it.each([
		[want({ upgrade_until: null }), '2026-12-15T00:00:00Z'],
		[
			want({ upgrade_allowed: false, upgrade_until: '2026-12-27T00:00:00Z' }),
			'2026-12-15T00:00:00Z'
		],
		[want({ upgrade_until: '2026-12-27T00:00:00Z' }), undefined]
	])('none without a window %#', (w, got) => expect(upgradeWindow(w, got, now)).toBeNull());
});

describe('applyWantEvent', () => {
	const list = [want({ id: 'a' }), want({ id: 'b' })];
	it.each([
		[{ type: 'created', watch_pattern: want({ id: 'c' }) }, ['c', 'a', 'b']],
		[{ type: 'created', watch_pattern: want({ id: 'a' }) }, ['a', 'b']],
		[{ type: 'deleted', id: 'a' }, ['b']],
		[{ type: 'updated', watch_pattern: want({ id: 'b', enabled: false }) }, ['a', 'b']]
	])('%o', (e, ids) => expect(applyWantEvent(list, e).map((w) => w.id)).toEqual(ids));
	it('replaces an updated want', () =>
		expect(
			applyWantEvent(list, { type: 'updated', watch_pattern: want({ id: 'b', enabled: false }) })[1]
				.enabled
		).toBe(false));
});
