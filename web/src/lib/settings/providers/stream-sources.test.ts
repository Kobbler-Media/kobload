import { describe, expect, it } from 'vitest';
import type { StreamSourceRow, When } from '#lib/api/stream-sources.js';
import { choices, moveRow } from './stream-sources.js';

const rows = (...list: [string, When][]): StreamSourceRow[] =>
	list.map(([source, when]) => ({ source, on: true, when }));

describe('moveRow', () => {
	const list = rows(
		['index', 'always'],
		['zilean', 'if_nothing'],
		['eztv', 'with_above'],
		['a', 'if_nothing'],
		['b', 'with_above']
	);

	it.each([
		[
			'a row that others went with leaves its place to the next',
			1,
			4,
			rows(
				['index', 'always'],
				['eztv', 'if_nothing'],
				['a', 'if_nothing'],
				['b', 'with_above'],
				['zilean', 'if_nothing']
			)
		],
		[
			'a row dropped between two that go together does not take the second along',
			0,
			3,
			rows(
				['zilean', 'if_nothing'],
				['eztv', 'with_above'],
				['a', 'if_nothing'],
				['index', 'always'],
				['b', 'if_nothing']
			)
		],
		[
			'a row that went with another goes with its new neighbour',
			4,
			1,
			rows(
				['index', 'always'],
				['b', 'with_above'],
				['zilean', 'if_nothing'],
				['eztv', 'with_above'],
				['a', 'if_nothing']
			)
		],
		[
			'at the top there is nothing to go with',
			4,
			0,
			rows(
				['b', 'if_nothing'],
				['index', 'always'],
				['zilean', 'if_nothing'],
				['eztv', 'with_above'],
				['a', 'if_nothing']
			)
		]
	])('%s', (_, from, to, expected) => {
		expect(moveRow(list, from, to)).toEqual(expected);
	});

	it('stays put past either end', () => {
		expect(moveRow(list, 0, -1)).toBe(list);
		expect(moveRow(list, 4, 5)).toBe(list);
	});
});

it('offers the first row nothing to go with', () => {
	expect(choices(0).map((c) => c.value)).toEqual(['always', 'if_nothing']);
	expect(choices(1)).toHaveLength(3);
});
