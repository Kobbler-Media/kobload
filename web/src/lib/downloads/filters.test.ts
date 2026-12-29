import { describe, expect, it } from 'vitest';
import { readFilters } from './filters.js';

describe('readFilters', () => {
	it.each([
		[
			'view=now&kind=tv&q=stick&day=2026-12-11&status=failed',
			{ view: 'now', kind: 'tv', q: 'stick', day: '2026-12-11', status: 'failed' }
		],
		[
			'view=bogus&kind=cats&day=yesterday&status=sleeping',
			{ view: '', kind: '', q: '', day: '', status: '' }
		],
		['', { view: '', kind: '', q: '', day: '', status: '' }]
	])('%s', (qs, want) => expect(readFilters(new URLSearchParams(qs))).toEqual(want));
});
