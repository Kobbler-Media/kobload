import { describe, expect, it } from 'vitest';
import { classify } from './session.js';

describe('classify', () => {
	it.each([
		[200, 'authed'],
		[204, 'authed'],
		[401, 'anon'],
		[null, 'unreachable'],
		[500, 'unreachable'],
		[502, 'unreachable'],
		[503, 'unreachable'],
		[504, 'unreachable'],
		[429, 'unreachable']
	] as const)('%s -> %s', (status, want) => {
		expect(classify(status)).toBe(want);
	});
});
