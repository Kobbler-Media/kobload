import { describe, expect, it } from 'vitest';
import { detailsWant, hasDetails } from './details.js';

describe('detailsWant', () => {
	it.each([
		[
			'tv',
			{ show_name: ' Stick ', season: '2', episode: '9' },
			{
				kind: 'tv_episode',
				show_name: 'Stick',
				season: '2',
				episode: '9',
				year: null,
				quality_profile_id: 'p'
			}
		],
		[
			'tv',
			{ show_name: 'Stick', season: 2, year: 2026 },
			{ kind: 'tv_season', show_name: 'Stick', season: '2', year: 2026, quality_profile_id: 'p' }
		],
		[
			'movies',
			{ title: 'Dune', year: '2026' },
			{ kind: 'movie', title: 'Dune', year: 2026, quality_profile_id: 'p' }
		],
		[
			'ebooks',
			{ title: 'Dune', isbn: '123' },
			{ kind: 'book', title: 'Dune', author: null, isbn: '123' }
		],
		[
			'audiobooks',
			{ title: 'Dune', narrator: 'N' },
			{ kind: 'audiobook', title: 'Dune', author: null, narrator: 'N' }
		],
		[
			'misc',
			{ title: 'Saga', issue: '4' },
			{ kind: 'comic', title: 'Saga', series: null, issue: 4, year: null }
		],
		['music', { artist: 'A' }, { kind: 'music', artist: 'A', album: null, year: null }],
		[
			'games',
			{ title: 'G', platform: 'PC' },
			{ kind: 'game', title: 'G', platform: 'PC', year: null }
		],
		[
			'software',
			{ name: 'S', version: '2' },
			{ kind: 'software', name: 'S', version: '2', platform: null }
		],
		['tv', { show_name: 'Stick' }, null],
		['movies', { year: 2026 }, null],
		['', { title: 'x' }, null]
	])('%s %o', (type, d, want) => expect(detailsWant(type, d, 'p')).toEqual(want));
});

describe('hasDetails', () => {
	it.each([
		['movies', { title: '' }, false],
		['movies', { year: 2026 }, true],
		['movies', { author: 'left over from Books' }, false]
	])('%s %o', (type, d, has) => expect(hasDetails(type, d)).toBe(has));
});
