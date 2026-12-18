import { describe, expect, it, vi } from 'vitest';
import type { ApiKey } from '#lib/api/keys.js';
import { eventsLabel, keySub, keyTail, kobblerKey, shortUrl, sortKeys } from './connections.js';

const key = (over: Partial<ApiKey>): ApiKey => ({
	id: 'k',
	name: 'Kobbler',
	last4: '7f3a',
	last_used_at: null,
	created_at: '2026-12-01T00:00:00Z',
	revoked: false,
	...over
});

describe('keyTail', () => {
	it.each<[string | null | undefined, string]>([
		['7f3a', '…7f3a'],
		[null, ''],
		[undefined, '']
	])('%s', (k, want) => expect(keyTail(k)).toBe(want));
});

describe('keySub', () => {
	it('never shows more than the last four', () => {
		vi.setSystemTime(new Date('2026-12-18T12:00:00Z'));
		expect(keySub(key({ last_used_at: '2026-12-18T11:58:00Z' }))).toBe('…7f3a · used 2m ago');
		expect(keySub(key({}))).toBe('…7f3a · never used');
		expect(keySub(key({ revoked: true }))).toBe('…7f3a · revoked');
		expect(keySub(key({ last4: null }))).toBe('never used');
		vi.useRealTimers();
	});
});

describe('sortKeys', () => {
	it('puts live keys first, newest first', () =>
		expect(
			sortKeys([
				key({ id: 'old', created_at: '2026-01-01T00:00:00Z' }),
				key({ id: 'gone', revoked: true, created_at: '2026-12-10T00:00:00Z' }),
				key({ id: 'new', created_at: '2026-12-01T00:00:00Z' })
			]).map((k) => k.id)
		).toEqual(['new', 'old', 'gone']));
});

describe('kobblerKey', () => {
	it('picks the most recently used live Kobbler key', () =>
		expect(
			kobblerKey([
				key({ id: 'a', last_used_at: '2026-12-01T00:00:00Z' }),
				key({ id: 'b', last_used_at: '2026-12-17T00:00:00Z' }),
				key({ id: 'c', revoked: true, last_used_at: '2026-12-18T00:00:00Z' }),
				key({ id: 'd', name: 'Sonarr', last_used_at: '2026-12-18T00:00:00Z' })
			])?.id
		).toBe('b'));
	it('is undefined without one', () =>
		expect(kobblerKey([key({ name: 'Other' })])).toBeUndefined());
});

describe('eventsLabel', () => {
	it.each<[string[], string]>([
		[[], 'Every download event'],
		[['download.completed', 'download.failed'], 'Finished, Failed']
	])('%j', (e, want) => expect(eventsLabel(e)).toBe(want));
});

it('shortUrl drops the scheme', () =>
	expect(shortUrl('https://hooks.example.com/x/')).toBe('hooks.example.com/x'));
