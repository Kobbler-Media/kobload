import { describe, expect, it } from 'vitest';
import { backoffMs, streamUrl } from './stream.js';

describe('streamUrl', () => {
	it.each([
		['/api/v1/downloads/stream', 'abc', '/api/v1/downloads/stream?token=abc'],
		['/api/v1/overview/stream?range=7d', 'abc', '/api/v1/overview/stream?range=7d&token=abc'],
		['/s', 'a+b/c', '/s?token=a%2Bb%2Fc']
	])('%s', (path, token, want) => {
		expect(streamUrl(path, token)).toBe(want);
	});
});

describe('backoffMs', () => {
	it.each([
		[0, 1000],
		[1, 2000],
		[4, 30000],
		[5, 60000],
		[50, 60000]
	])('attempt %i waits %i ms', (n, ms) => {
		expect(backoffMs(n)).toBe(ms);
	});
});
