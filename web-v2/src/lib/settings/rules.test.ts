import { describe, expect, it } from 'vitest';
import type { QualityProfile } from '#lib/api/quality.js';
import {
	formatMinutes,
	formatWindow,
	fromNeverTake,
	groupByKind,
	neverTake,
	orderOf,
	orderSentence,
	orderToPriority,
	pictureOf,
	pictureOptions,
	pictureToMax,
	rulesSummary,
	parseTarget,
	setCinema,
	skipsCinema,
	targetExample,
	withValues
} from './rules.js';

const profile = (over: Partial<QualityProfile> = {}): QualityProfile => ({
	id: 'p',
	name: 'Movies - 1080p',
	media_kind: 'movie',
	min_resolution: null,
	max_resolution: '1080p',
	preferred_sources: ['bluray', 'web-dl', 'webrip'],
	preferred_codecs: [],
	preferred_audio: [],
	preferred_languages: ['english'],
	rejected_sources: ['cam', 'ts', 'telecine'],
	rejected_languages: [],
	rejected_terms: [],
	reject_hardcoded_subs: true,
	use_trash_filters: true,
	reject_remux: false,
	upgrade_cutoff_score: 1.05,
	target_gb_per_hour: null,
	is_default: true,
	created_at: '',
	updated_at: '',
	...over
});

describe('groupByKind', () => {
	it('puts TV, then movies, then everything else, names in order', () => {
		const g = groupByKind([
			profile({ name: 'B', media_kind: 'movie' }),
			profile({ name: 'Books', media_kind: 'book' }),
			profile({ name: 'TV 2', media_kind: 'tv' }),
			profile({ name: 'A', media_kind: 'movie' })
		]);
		expect(g.map((x) => [x.label, x.items.map((i) => i.name)])).toEqual([
			['TV', ['TV 2']],
			['Movies', ['A', 'B']],
			['Other', ['Books']]
		]);
	});
	it('leaves out empty groups', () =>
		expect(groupByKind([profile()]).map((g) => g.kind)).toEqual(['movie']));
});

describe('picture', () => {
	it.each<[string | null, string]>([
		['1080p', '1080p'],
		[null, 'any']
	])('max %s reads as %s', (max, want) => expect(pictureOf({ max_resolution: max })).toBe(want));
	it('Any clears the limit', () => expect(pictureToMax('any')).toBeNull());
	it('keeps an unusual saved value choosable', () =>
		expect(pictureOptions('480p').map((o) => o.value)).toEqual([
			'480p',
			'720p',
			'1080p',
			'2160p',
			'any'
		]));
	it('shows 2160p as 4K', () =>
		expect(pictureOptions(null).find((o) => o.value === '2160p')?.label).toBe('4K'));
});

describe('cinema recordings', () => {
	it.each<[string[], boolean]>([
		[['cam', 'ts', 'telecine'], true],
		[['cam', 'ts'], false],
		[[], false]
	])('%j skips: %s', (s, want) => expect(skipsCinema(s)).toBe(want));
	it('turning it on adds all three once', () =>
		expect(setCinema(['cam', 'dvd'], true)).toEqual(['cam', 'ts', 'telecine', 'dvd']));
	it('turning it off keeps the others', () =>
		expect(setCinema(['cam', 'ts', 'telecine', 'dvd'], false)).toEqual(['dvd']));
});

describe('never take', () => {
	it('round-trips sources and the two switches', () => {
		const p = profile({
			rejected_sources: ['cam', 'dvd'],
			reject_hardcoded_subs: true,
			reject_remux: true
		});
		expect(fromNeverTake(neverTake(p))).toEqual({
			rejected_sources: ['cam', 'dvd'],
			reject_hardcoded_subs: true,
			reject_remux: true
		});
	});
	it('clearing everything turns both switches off', () =>
		expect(fromNeverTake([])).toEqual({
			rejected_sources: [],
			reject_hardcoded_subs: false,
			reject_remux: false
		}));
});

describe('withValues', () => {
	it('adds saved values the list does not know', () =>
		expect(withValues([{ value: 'a', label: 'A' }], ['a', 'zz'])).toEqual([
			{ value: 'a', label: 'A' },
			{ value: 'zz', label: 'zz' }
		]));
});

describe('rulesSummary', () => {
	it('says it in words', () =>
		expect(rulesSummary(profile())).toBe(
			'Up to 1080p · prefers Blu-ray, Web download · skips cinema recordings · stops improving at 1.05'
		));
	it.each<[string | null, string | null, string]>([
		['1080p', null, '1080p or better'],
		['720p', '1080p', '720p to 1080p'],
		[null, null, 'Any picture'],
		[null, '2160p', 'Up to 4K']
	])('min %s max %s', (min, max, want) =>
		expect(
			rulesSummary(
				profile({
					min_resolution: min,
					max_resolution: max,
					preferred_sources: [],
					rejected_sources: [],
					upgrade_cutoff_score: null
				})
			)
		).toBe(want)
	);
});

describe('target size', () => {
	it('shows in the summary', () =>
		expect(rulesSummary(profile({ target_gb_per_hour: 3 }))).toContain('about 3 GB an hour'));
	it.each<[string | number | null, string, string]>([
		[3, 'movie', 'About 6 GB for a 2-hour film.'],
		['3', 'tv', 'About 2.3 GB for a 45-minute episode.'],
		[null, 'movie', ''],
		['', 'tv', ''],
		[-1, 'movie', '']
	])('%s for %s', (gb, kind, want) => expect(targetExample(gb, kind)).toBe(want));
	it.each<[string | number | null, number | null]>([
		['', null],
		[null, null],
		[2.5, 2.5],
		['3', 3]
	])('reads %j as %s', (typed, want) => expect(parseTarget(typed)).toBe(want));
	it.each([0, -2, 'x'])('turns %s down', (typed) => expect(() => parseTarget(typed)).toThrow());
});

describe('durations', () => {
	it.each<[number | null, string]>([
		[0, 'straight away'],
		[null, 'straight away'],
		[45, '45m'],
		[150, '2h 30m'],
		[1440, '1 day'],
		[3000, '2 days 2h']
	])('formatMinutes(%s) = %s', (m, want) => expect(formatMinutes(m)).toBe(want));
	it.each<[number, string]>([
		[0, 'Never'],
		[720, '30 days'],
		[168, '1 week'],
		[336, '2 weeks'],
		[24, '1 day'],
		[5, '5 hours']
	])('formatWindow(%s) = %s', (h, want) => expect(formatWindow(h)).toBe(want));
});

describe('protocol order', () => {
	it.each<[string[], string]>([
		[['usenet', 'torrent'], 'usenet'],
		[['torrent'], 'torrent'],
		[[], 'none']
	])('%j is %s', (p, want) => expect(orderOf(p)).toBe(want));
	it('round-trips', () => {
		for (const o of ['usenet', 'torrent', 'none'] as const)
			expect(orderOf(orderToPriority(o))).toBe(o);
	});
	it.each<[string[], number | null, string]>([
		[['usenet', 'torrent'], 150, 'Usenet first, torrents after 2h 30m'],
		[['torrent', 'usenet'], 0, 'Torrents first, usenet straight after'],
		[[], 30, 'No preference: whichever turns up first']
	])('%j after %s', (p, d, want) => expect(orderSentence(p, d)).toBe(want));
});
