import { describe, expect, it } from 'vitest';
import type { ReleaseResult } from '#lib/api/search.js';
import { want } from '#lib/wanted/fixtures.js';
import { buildWant, canGrab, grabRequest, readAs, rulesFor, rulesKind, score100 } from './find.js';

describe('rulesKind', () => {
	it.each([
		['tv', 'tv'],
		['sports', 'tv'],
		['movies', 'movie'],
		['ebooks', null],
		['', null]
	])('%s -> %s', (mt, kind) => expect(rulesKind(mt)).toBe(kind));

	it('filters rules to the kind', () => {
		const all = [
			{ id: '1', name: 'TV 1080p', media_kind: 'tv' },
			{ id: '2', name: 'Movies 4K', media_kind: 'movie' }
		];
		expect(rulesFor(all, 'sports').map((r) => r.id)).toEqual(['1']);
		expect(rulesFor(all, 'ebooks')).toEqual([]);
	});
});

describe('buildWant', () => {
	it.each([
		[
			{ type: 'tv', show_name: 'Stick', season: 2, episodes: [9] },
			{
				kind: 'tv_episode',
				show_name: 'Stick',
				season: '2',
				episode: '9',
				year: null,
				quality_profile_id: 'p'
			},
			'Stick, season 2 episode 9'
		],
		[
			{ type: 'tv', show_name: 'Stick', season: 2 },
			{ kind: 'tv_season', show_name: 'Stick', season: '2', year: null, quality_profile_id: 'p' },
			'Stick, season 2'
		],
		[
			{ type: 'movie', title: 'Clayface', year: 2026 },
			{ kind: 'movie', title: 'Clayface', year: 2026, quality_profile_id: 'p' },
			'Clayface (2026)'
		]
	])('%o', (media, want, said) => {
		const w = buildWant(media, 'p');
		expect(w).toEqual(want);
		expect(readAs(w!)).toBe(said);
	});

	it('describes a sport event', () => {
		const w = buildWant(
			{ type: 'sport', league_name: 'MotoGP', season: 2026, round: 1, location: 'Thailand' },
			null
		);
		expect(w).toMatchObject({
			kind: 'sport_event',
			league_name: 'MotoGP',
			season: '2026',
			round: 1,
			quality_profile_id: null
		});
		expect(readAs(w!)).toBe('MotoGP 2026 round 1 Thailand');
	});

	it.each([
		[{ type: 'tv', show_name: 'Stick' }],
		[{ type: 'movie', title: '' }],
		[{ type: 'book', title: 'Dune' }],
		[{ type: 'unknown', cleaned_title: 'x' }]
	])('gives up on %o', (media) => expect(buildWant(media, 'p')).toBeNull());
});

describe('score100', () => {
	it.each([
		[{ total_score: 1.84 }, 92],
		[{ total_score: 2.6 }, 100],
		[{ total_score: -0.2 }, 0],
		[{ match_score: 0.5 }, 50],
		[{}, 0]
	])('%o -> %i', (r, s) => expect(score100(r)).toBe(s));
});

describe('grabRequest', () => {
	const r: ReleaseResult = {
		guid: 'g',
		title: 'Stick.S02E09',
		size: 1,
		indexer: 'NZBgeek',
		protocol: 'usenet',
		decision: 'candidate',
		download_url: 'http://x'
	};

	it('prefers the magnet and carries the rules and kind', () => {
		expect(grabRequest({ ...r, magnet_url: 'magnet:?x' }, 'tv', 'p')).toMatchObject({
			source: 'NZBgeek',
			name: 'Stick.S02E09',
			download_url: 'magnet:?x',
			quality_profile_id: 'p',
			media_kind: 'tv'
		});
	});

	it('tells Kobbler when the pick is for a want', () => {
		const w = want({ metadata: { movie_id: 'm' } });
		expect(grabRequest(r, 'tv', 'other', w)).toMatchObject({
			callback_url: 'http://kobbler/cb',
			metadata: { movie_id: 'm', origin: 'manual-search', pattern_id: 'w1' },
			quality_profile_id: 'p1',
			media_kind: undefined
		});
	});

	it('leaves the kind out for any kind', () => {
		expect(grabRequest(r, '', null).media_kind).toBeUndefined();
	});

	it('knows when there is nothing to fetch', () => {
		expect(canGrab(r)).toBe(true);
		expect(canGrab({ ...r, download_url: undefined })).toBe(false);
	});
});
