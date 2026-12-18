import { expect, it } from 'vitest';
import { readName } from './reading.js';

it('reads an episode', () => {
	expect(
		readName({
			input: 'Bad.Monkey.S02E02.1080p.ATVP.WEB-DL.DDP5.1.Atmos.H.264-FLUX',
			parsed: {
				title: 'Bad Monkey',
				media: { type: 'tv', show_name: 'Bad Monkey', season: 2, episodes: [2] },
				quality: {
					resolution: '1080p',
					source: 'WEB-DL',
					streaming_service: 'ATVP',
					codec: 'H.264',
					audio: 'DDP5.1',
					is_atmos: true,
					is_repack: true
				},
				release_group: 'FLUX',
				confidence: 0.92
			}
		})
	).toEqual([
		['What', 'TV episode'],
		['Title', 'Bad Monkey'],
		['Episode', 'S02E02'],
		['Picture', '1080p'],
		['Source', 'WEB-DL'],
		['From', 'ATVP'],
		['Video', 'H.264'],
		['Sound', 'DDP5.1'],
		['Extras', 'Repack, Atmos'],
		['Group', 'FLUX'],
		['How sure', '92%']
	]);
});

it('reads a film and a season pack', () => {
	expect(
		readName({
			input: 'x',
			parsed: {
				title: 'Dune',
				media: { type: 'movie', title: 'Dune', year: 2021 },
				quality: {},
				confidence: 1
			}
		})
	).toEqual([
		['What', 'Film'],
		['Title', 'Dune'],
		['Year', '2021'],
		['How sure', '100%']
	]);
	expect(
		readName({
			input: 'x',
			parsed: {
				title: 'Stick',
				media: { type: 'tv', show_name: 'Stick', season: 1, is_pack: true },
				quality: {},
				confidence: 0.5
			}
		})[2]
	).toEqual(['Season', '1, the whole season']);
});
