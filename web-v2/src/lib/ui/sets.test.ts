import { describe, expect, it } from 'vitest';
import { toggled, withEach } from './sets.js';

describe('toggled', () => {
	it.each([
		[[], 1, [1]],
		[[1, 2], 1, [2]],
		[[2], 1, [2, 1]]
	])('%j toggling %j gives %j', (start, v, want) => {
		const before = new Set(start);
		expect([...toggled(before, v)]).toEqual(want);
		expect([...before]).toEqual(start);
	});
});

describe('withEach', () => {
	it.each([
		[[1], [2, 3], true, [1, 2, 3]],
		[[1, 2, 3], [1, 3], false, [2]],
		[[1], [1], true, [1]],
		[[1], [], false, [1]]
	])('%j with %j on=%j gives %j', (start, vs, on, want) => {
		const before = new Set(start);
		expect([...withEach(before, vs, on)]).toEqual(want);
		expect([...before]).toEqual(start);
	});
});
