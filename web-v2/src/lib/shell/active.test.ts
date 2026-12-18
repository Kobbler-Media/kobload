import { describe, expect, it } from 'vitest';
import { activeHref, routePath } from './active.js';

describe('routePath', () => {
	it.each([
		[null, '/'],
		['/(app)', '/'],
		['/(app)/downloads/[id]', '/downloads/[id]'],
		['/login', '/login']
	])('%s -> %s', (id, want) => {
		expect(routePath(id)).toBe(want);
	});
});

describe('activeHref', () => {
	const hrefs = ['/', '/downloads', '/settings', '/troubleshoot'];
	it.each([
		['/', '/'],
		['/downloads', '/downloads'],
		['/downloads/[id]', '/downloads'],
		['/settings/[section]', '/settings'],
		['/downloadsx', undefined],
		['/account', undefined]
	])('%s -> %s', (path, want) => {
		expect(activeHref(path, hrefs)).toBe(want);
	});
});
