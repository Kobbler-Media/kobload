import { describe, expect, it } from 'vitest';
import type { Tone } from '#lib/api/types.js';
import { pill, ticks, toTone } from './tone.js';

describe('toTone', () => {
	it.each([
		['ok', 'ok'],
		['warn', 'warn'],
		['err', 'bad'],
		['live', 'busy'],
		['neutral', 'quiet'],
		['unknown', 'quiet']
	])('%s -> %s', (api, ui) => {
		expect(toTone(api as Tone)).toBe(ui);
	});
});

describe('pill', () => {
	it('keeps the label and maps the tone', () => {
		expect(pill({ label: 'Downloading 74%', tone: 'live' })).toEqual({
			label: 'Downloading 74%',
			tone: 'busy'
		});
	});
});

describe('ticks', () => {
	it('maps ok to ok and anything else to err', () => {
		expect(
			ticks({
				ticks: [
					{ ok: true, title: 'Signed in' },
					{ ok: false, title: 'No caps', body: 'Timed out' }
				]
			})
		).toEqual([
			{ state: 'ok', title: 'Signed in', body: undefined },
			{ state: 'err', title: 'No caps', body: 'Timed out' }
		]);
	});
});
