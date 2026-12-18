import { describe, expect, it } from 'vitest';
import { cookieLook, lookCookie, lookToApply } from './look.js';

describe('lookCookie', () => {
	it.each(['v2', 'classic'] as const)('sets %s site-wide for a year', (look) => {
		expect(lookCookie(look)).toBe(`kobload_ui=${look}; path=/; max-age=31536000; samesite=lax`);
	});
});

describe('cookieLook', () => {
	it.each([
		['', 'classic'],
		['kobload_ui=v2', 'v2'],
		['a=1; kobload_ui=v2; b=2', 'v2'],
		['kobload_ui=classic', 'classic'],
		['kobload_ui=other', 'classic'],
		['kobbler_ui=v2', 'classic']
	] as const)('%j -> %s', (cookies, want) => {
		expect(cookieLook(cookies)).toBe(want);
	});
});

describe('lookToApply', () => {
	it.each([
		[undefined, 'kobload_ui=v2', null],
		['v2', 'kobload_ui=v2', null],
		['classic', '', null],
		['classic', 'kobload_ui=v2', 'classic'],
		['v2', '', 'v2'],
		['v2', 'kobload_ui=classic', 'v2']
	] as const)('server %s, cookie %j -> %s', (server, cookies, want) => {
		expect(lookToApply(server, cookies)).toBe(want);
	});
});
