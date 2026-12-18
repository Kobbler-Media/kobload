import { describe, expect, it } from 'vitest';
import type { LoggedRelease, SessionDetail } from '#lib/api/logs.js';
import {
	breakdownLines,
	compareRows,
	decision,
	ranked,
	rightChecks,
	searchedBy,
	thingOf,
	verdict
} from './scoring.js';

const rel = (o: Partial<LoggedRelease>): LoggedRelease => ({
	id: 'r',
	provider_call_id: null,
	release_title: 'Clayface.2026.1080p.WEB.h264-ETHEL',
	release_guid: null,
	release_size: 4.1 * 1024 ** 3,
	protocol: 'usenet',
	indexer_name: 'altHUB',
	match_score: 1,
	matched_pattern: 'clayface',
	match_mode: 'fuzzy',
	quality_score: 0.6,
	quality_score_breakdown: { total: 0.6, resolution_tier: 0.4, preferred_source: 0.2 },
	total_score: 1.62,
	parsed_quality: { resolution: '1080p', source: 'WEB', audio: 'AAC 2.0' },
	structural_result: {
		checked: true,
		matched: true,
		parsed_title: 'Clayface',
		parsed_year: 2026,
		want_year: 2026
	},
	match_explanation: { matched: [], contradictions: [], unexplained: [] },
	decision: 'candidate',
	decision_reason: null,
	episode_key: null,
	is_best: false,
	release_data: null,
	score: 81,
	match_percent: 100,
	score_parts: [
		{ key: 'match', points: 50 },
		{ key: 'preferred_source', points: 10 },
		{ key: 'resolution_tier', points: 20 },
		{ key: 'tie_breakers', points: 1 }
	],
	...o
});

const best = rel({
	id: 'b',
	is_best: true,
	decision: 'best',
	total_score: 1.84,
	quality_score: 0.8,
	quality_score_breakdown: {
		total: 0.8,
		resolution_tier: 0.4,
		preferred_source: 0.2,
		atmos_dtsx: 0.12,
		proper_repack: 0.08
	},
	score: 92,
	score_parts: [
		{ key: 'atmos_dtsx', points: 6 },
		{ key: 'tie_breakers', points: 2 },
		{ key: 'match', points: 50 },
		{ key: 'preferred_source', points: 10 },
		{ key: 'proper_repack', points: 4 },
		{ key: 'resolution_tier', points: 20 }
	],
	parsed_quality: { resolution: '1080p', source: 'WEB-DL', audio: 'DD+ 5.1 Atmos', is_repack: true }
});
const second = rel({ id: 'c' });
const cam = rel({
	id: 'x',
	decision: 'rejected_quality',
	total_score: 0.4,
	score: 0,
	quality_score_breakdown: { total: -1, rejected: true, rejected_reason: 'filmed in a cinema' },
	parsed_quality: { resolution: '720p' }
});
const wrongYear = rel({
	id: 'y',
	decision: 'rejected_structural',
	structural_result: { checked: true, matched: false, parsed_year: 2024, want_year: 2026 }
});

const session = (o: Partial<SessionDetail> = {}): SessionDetail => ({
	id: 's',
	trigger_type: 'want',
	watch_pattern_id: 'p',
	indexer_source_id: null,
	is_test: false,
	outcome: 'downloaded',
	download_id: null,
	releases_evaluated: 4,
	search_queries: [],
	error_message: null,
	started_at: '',
	finished_at: '',
	duration_ms: 1900,
	created_at: '',
	pattern_name: null,
	source_name: null,
	pattern_metadata: null,
	provider_calls: [],
	releases: [cam, second, best, wrongYear],
	...o
});

it('ranks best first and ruled-out last', () => {
	expect(ranked([cam, second, best, wrongYear]).map((r) => r.id)).toEqual(['b', 'c', 'y', 'x']);
});

it('thingOf reads what was wanted', () => {
	expect(thingOf(session())).toBe('film');
	expect(
		thingOf(
			session({
				releases: [
					rel({
						structural_result: { checked: true, matched: true, want_season: 2, want_episode: 8 }
					})
				]
			})
		)
	).toBe('episode');
	expect(thingOf(session({ releases: [rel({ structural_result: null })] }))).toBe('match');
});

describe('decision', () => {
	it('best was grabbed', () =>
		expect(decision(best, best, 'film', true)).toEqual({
			lead: 'Grabbed.',
			rest: 'Highest score, right film.',
			tone: 'ok'
		}));
	it('lower ones say why', () =>
		expect(decision(second, best, 'film', true).rest).toBe(
			'Right film. Lower: no Atmos, not a repack.'
		));
	it('quality reject', () =>
		expect(decision(cam, best, 'film', true)).toEqual({
			lead: 'Ruled out:',
			rest: 'filmed in a cinema (720p).',
			tone: 'bad'
		}));
	it('structural reject', () =>
		expect(decision(wrongYear, best, 'film', true).rest).toBe(
			'a different year (2024, wanted 2026).'
		));
	it('episode reject', () =>
		expect(
			decision(
				rel({
					decision: 'rejected_structural',
					structural_result: {
						checked: true,
						matched: false,
						parsed_season: 2,
						parsed_episode: 7,
						want_season: 2,
						want_episode: 8
					}
				}),
				best,
				'episode',
				false
			).rest
		).toBe('a different episode (E07, wanted E08).'));
	it('match reject', () =>
		expect(
			decision(
				rel({ decision: 'rejected_match', match_score: 0.42, match_percent: 42 }),
				best,
				'film',
				false
			).rest
		).toBe('a different title (name matched 42%).'));
	it('unknown reject keeps its reason', () =>
		expect(
			decision(
				rel({ decision: 'rejected_size', decision_reason: 'too small' }),
				best,
				'film',
				false
			).rest
		).toBe('size: too small.'));
});

describe('verdict', () => {
	it('board sentence', () =>
		expect(verdict(session())).toBe(
			"Picked #1. One other was the right film but scored lower. Two weren't this film or broke your rules."
		));
	it('error', () =>
		expect(verdict(session({ error_message: 'NZBFinder timed out' }))).toBe(
			'The search went wrong: NZBFinder timed out'
		));
	it('empty', () =>
		expect(verdict(session({ releases: [] }))).toBe('No site had anything for this search.'));
	it('nothing picked', () =>
		expect(verdict(session({ releases: [second, cam] }))).toBe(
			"Nothing was good enough to pick. One release was the right film but scored lower. One wasn't this film or broke your rules."
		));
});

it('breakdown lines put the name first and tie-breakers last', () => {
	const lines = breakdownLines(best);
	expect(lines[0]).toEqual({ label: 'Name matches what we want', points: 50 });
	expect(lines.at(-1)).toEqual({
		label: 'Tie-breakers: seeders, how fresh, exact episode',
		points: 2
	});
	expect(lines.find((l) => l.label === 'Dolby Atmos or DTS:X sound')?.points).toBe(6);
	expect(lines.reduce((n, l) => n + l.points, 0)).toBe(best.score);
});

it('right-film checks', () => {
	expect(rightChecks(best)).toEqual([
		{ label: 'Title', value: 'Clayface', ok: true },
		{ label: 'Year', value: '2026', ok: true },
		{ label: "Words we couldn't place", value: 'none', ok: true }
	]);
	expect(rightChecks(wrongYear).find((c) => c.label === 'Year')).toEqual({
		label: 'Year',
		value: '2024',
		ok: false
	});
});

it('compare marks the better side', () => {
	const rows = compareRows(best, second);
	expect(rows.find((r) => r.label === 'Score')).toEqual({
		label: 'Score',
		a: '92',
		b: '81',
		better: 'a'
	});
	expect(rows.find((r) => r.label === 'Repack')).toMatchObject({ a: 'Yes', b: 'No', better: 'a' });
	expect(rows.find((r) => r.label === 'Picture')?.better).toBeUndefined();
});

describe('searchedBy', () => {
	it.each([
		[{ tmdb_id: 123 }, null, 'Searched by TMDB id'],
		[{ imdbid: 'tt1', tvdbid: null }, null, 'Searched by IMDb id'],
		[null, 'search', 'Searched by name'],
		[{}, 'rss', 'Read its newest releases']
	])('%#', (ids, type, want) =>
		expect(searchedBy({ external_ids: ids, search_type: type })).toBe(want)
	);
});
