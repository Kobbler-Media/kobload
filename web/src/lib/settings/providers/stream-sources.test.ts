import { describe, expect, it } from 'vitest';
import type { StreamSource, StreamSources } from '#lib/api/stream-sources.js';
import { moveTo, places, placeOf, toSave, usenetNote, type Place } from './stream-sources.js';

const s = (source: string, idle: StreamSource['idle'] = null): StreamSource => ({
	source,
	name: source,
	idle
});

const sources: StreamSources = {
	groups: [[s('index'), s('usenet')], [s('zilean')], [s('a'), s('b'), s('c', 'disabled')]],
	off: [s('eztv'), s('never', 'not_for_streams')]
};

describe('moveTo', () => {
	it.each<[string, string, Place, string[][], string[]]>([
		['into another group', 'a', 0, [['index', 'usenet', 'a'], ['zilean'], ['b', 'c']], ['eztv']],
		[
			'out of a group, which goes when empty',
			'zilean',
			'off',
			[
				['index', 'usenet'],
				['a', 'b', 'c']
			],
			['eztv', 'zilean']
		],
		[
			'into a group of its own',
			'b',
			3,
			[['index', 'usenet'], ['zilean'], ['a', 'c'], ['b']],
			['eztv']
		],
		[
			'back on',
			'eztv',
			1,
			[
				['index', 'usenet'],
				['zilean', 'eztv'],
				['a', 'b', 'c']
			],
			[]
		]
	])('moves a source %s', (_, source, to, groups, off) => {
		expect(toSave(moveTo(sources, source, to))).toEqual({ groups, off });
	});

	it('leaves alone what is there already, unknown, or never used for streams', () => {
		expect(moveTo(sources, 'a', 2)).toBe(sources);
		expect(moveTo(sources, 'x', 0)).toBe(sources);
		expect(moveTo(sources, 'never', 0)).toBe(sources);
	});
});

it('knows where a source is', () => {
	expect(placeOf(sources, 'b')).toBe(2);
	expect(placeOf(sources, 'eztv')).toBe('off');
});

it('tells the places apart', () => {
	expect(places(sources).map((p) => p.label)).toEqual([
		'Ask first: index, usenet',
		'If nothing found: zilean',
		'If still nothing: a + 2',
		'A new group after these',
		'Off'
	]);
});

it('explains usenet only where a group comes after it', () => {
	expect(usenetNote(sources, 0)).toBe(true);
	expect(usenetNote({ ...sources, groups: [sources.groups[0]] }, 0)).toBe(false);
	expect(usenetNote(sources, 1)).toBe(false);
});
