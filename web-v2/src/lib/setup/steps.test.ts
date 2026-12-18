import { describe, expect, it } from 'vitest';
import type { QualityProfile } from '#lib/api/quality.js';
import { done, firstOpen, tasteOf, tastePatches, waysFrom, type Have } from './steps.js';

const have = (o: Partial<Have> = {}): Have => ({
	servers: 0,
	debrid: [],
	torrentApps: 0,
	indexers: 0,
	keys: [],
	tasteChosen: false,
	...o
});
const key = (o: object) => ({
	id: 'k',
	name: 'Kobbler',
	key: null,
	last_used_at: null,
	created_at: '',
	revoked: false,
	...o
});

describe('setup', () => {
	it('guesses the ways from what exists, ignoring the own-engine debrid entry', () => {
		expect(waysFrom(have({ servers: 1, debrid: [{ provider_type: 'usenet' }] }))).toEqual([
			'usenet'
		]);
		expect(waysFrom(have({ torrentApps: 1, debrid: [{ provider_type: 'real_debrid' }] }))).toEqual([
			'torrents',
			'debrid'
		]);
	});

	it.each<[string, Partial<Have>, string[], string[]]>([
		['nothing yet', {}, [], []],
		['usenet account only', { servers: 1 }, ['usenet', 'debrid'], ['ways']],
		[
			'accounts for every way',
			{ servers: 1, debrid: [{ provider_type: 'torbox' }] },
			['usenet', 'debrid'],
			['ways', 'accounts']
		],
		[
			'sites and a used key',
			{ indexers: 2, keys: [key({ last_used_at: '2026-12-18T00:00:00Z' })] },
			[],
			['search', 'kobbler']
		],
		['an unused key is not done', { keys: [key({})] }, [], []]
	])('ticks %s', (_, h, ways, want) => {
		const d = done(have(h), ways as never);
		expect(
			Object.entries(d)
				.filter(([, v]) => v)
				.map(([k]) => k)
		).toEqual(want);
	});

	it('opens on the first step still to do', () => {
		expect(
			firstOpen({ ways: true, accounts: true, search: false, kobbler: false, taste: false })
		).toBe(2);
		expect(
			firstOpen({ ways: true, accounts: true, search: true, kobbler: true, taste: true })
		).toBe(4);
	});

	it('applies a taste to the default movie and TV rules only, and reads it back', () => {
		const p = (o: Partial<QualityProfile>) =>
			({ id: o.media_kind, is_default: true, reject_remux: false, ...o }) as QualityProfile;
		const profiles = [
			p({ media_kind: 'movie', min_resolution: '1080p', max_resolution: '2160p' }),
			p({ media_kind: 'tv' }),
			p({ media_kind: 'book' }),
			p({ media_kind: 'movie', id: 'x', is_default: false })
		];
		expect(tastePatches(profiles, 'small').map((x) => [x.id, x.body.reject_remux])).toEqual([
			['movie', true],
			['tv', true]
		]);
		expect(tasteOf(profiles)).toBe('best');
		expect(tasteOf([])).toBeUndefined();
	});
});
