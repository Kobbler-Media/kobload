import { describe, expect, it } from 'vitest';
import type { DownloadListItem } from '#lib/api/types.js';
import { cleanupCounts, removeTitle } from './remove.js';

const dl = (o: Partial<DownloadListItem>): DownloadListItem => ({
	id: 'a',
	name: 'x',
	protocol: 'usenet',
	status: 'completed',
	progress: 1,
	created_at: '',
	updated_at: '',
	error: null,
	download_client_id: 'c',
	...o
});

describe('cleanupCounts', () => {
	const items = [
		dl({ protocol: 'usenet' }),
		dl({ protocol: 'torrent' }),
		dl({ protocol: 'torrent' }),
		dl({ protocol: 'torrent', status: 'downloading' }),
		dl({ protocol: 'usenet', download_client_id: null })
	];
	it('counts finished ones per protocol when clearing', () =>
		expect(cleanupCounts(items, 'clear')).toEqual({ torrent: 2, usenet: 1 }));
	it('counts active ones too when removing', () =>
		expect(cleanupCounts(items, 'remove')).toEqual({ torrent: 3, usenet: 1 }));
	it('trusts rows that do not say (newer list shape)', () =>
		expect(cleanupCounts([dl({ download_client_id: undefined })], 'remove')).toEqual({
			usenet: 1
		}));
});

describe('removeTitle', () => {
	it.each([
		[[dl({})], 'remove', 'Remove this download'],
		[[dl({ status: 'downloading' })], 'remove', 'Cancel this download'],
		[[dl({}), dl({})], 'remove', 'Remove 2 downloads'],
		[[], 'clear', 'Clear finished downloads']
	] as const)('%#', (items, mode, title) => expect(removeTitle([...items], mode)).toBe(title));
});
