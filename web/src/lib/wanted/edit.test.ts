import { describe, expect, it } from 'vitest';
import { want } from './fixtures.js';
import {
	dateInput,
	fromDateInput,
	fromKobbler,
	isDirty,
	rulesKind,
	toDraft,
	toUpdate
} from './edit.js';

describe('want edits', () => {
	it('drafts the editable fields on the 0..100 scale', () => {
		expect(toDraft(want())).toEqual({
			patterns: [],
			match_mode: 'fuzzy',
			min: 70,
			auto_download: true,
			rules: 'p1',
			upgrade_allowed: true
		});
		expect(
			toDraft(want({ min_score: null, media_want: { kind: 'book', title: 'x' } }))
		).toMatchObject({ min: 75, rules: '' });
	});

	it('is dirty only after a change', () => {
		const w = want();
		const d = toDraft(w);
		expect(isDirty(w, d)).toBe(false);
		expect(isDirty(w, { ...d, patterns: ['Dune 3'] })).toBe(true);
	});

	it('builds a full PUT body, rules inside media_want', () => {
		const w = want();
		const body = toUpdate(w, { ...toDraft(w), min: 55, rules: '', match_mode: 'exact' });
		expect(body).toMatchObject({
			source_system: 'kobbler',
			source_id: 'movie:1',
			callback_url: 'http://kobbler/cb',
			min_score: 0.55,
			match_mode: 'exact',
			enabled: true
		});
		expect(body.media_want).toEqual({
			kind: 'movie',
			title: 'Dune: Part Three',
			year: 2026,
			quality_profile_id: null
		});
	});

	it('leaves media_want alone for kinds without rules', () => {
		const w = want({ media_want: { kind: 'book', title: 'x' } });
		expect(toUpdate(w, toDraft(w)).media_want).toEqual({ kind: 'book', title: 'x' });
	});

	it.each([
		['movie', 'movie'],
		['tv_season', 'tv'],
		['sport_event', 'tv'],
		['book', null]
	])('rules for %s are %s', (kind, rk) =>
		expect(rulesKind(want({ media_want: { kind } }))).toBe(rk)
	);

	it('round-trips a date input', () => {
		expect(dateInput(fromDateInput('2027-01-16'))).toBe('2027-01-16');
		expect(fromDateInput('')).toBeNull();
		expect(dateInput(null)).toBe('');
	});

	it('lists what Kobbler sent', () => {
		const rows = fromKobbler(
			want({
				media_want: {
					kind: 'movie',
					title: 'x',
					identifiers: { tmdb_id: '1022487', imdb_id: null }
				},
				metadata: { series_index: 3 }
			})
		);
		expect(rows).toEqual([
			['Asked by', 'kobbler · movie:1'],
			['TMDB', '1022487'],
			['series index', '3'],
			['Tells Kobbler at', 'http://kobbler/cb']
		]);
	});
});
