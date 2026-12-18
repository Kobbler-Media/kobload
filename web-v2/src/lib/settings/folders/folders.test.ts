import { describe, expect, it, vi } from 'vitest';
import type { WatchFolder } from '#lib/api/watch-folders.js';
import { folderPill, folderProblem, folderSub, toListing } from './folders.js';

const folder = (over: Partial<WatchFolder> = {}): WatchFolder => ({
	id: 'f',
	path: '/srv/drop',
	name: 'Drop',
	enabled: true,
	recursive: true,
	media_type: 'tv',
	callback_url: 'http://kobbler/ingest',
	auth_token: null,
	scan_status: 'idle',
	scan_error: null,
	error_count: 0,
	next_retry_at: null,
	last_scan_at: null,
	created_at: '',
	updated_at: '',
	...over
});

describe('folderPill', () => {
	it.each<[Partial<WatchFolder>, string, string]>([
		[{ enabled: false, scan_status: 'error' }, 'Off', 'quiet'],
		[{ scan_status: 'error' }, 'Problem', 'bad'],
		[{ scan_status: 'scanning' }, 'Checking', 'busy'],
		[{}, 'Watching', 'ok']
	])('%j', (over, label, tone) => expect(folderPill(folder(over))).toEqual({ label, tone }));
});

describe('folderSub', () => {
	it('says what, where, when', () => {
		vi.setSystemTime(new Date('2026-12-18T12:00:00Z'));
		expect(folderSub(folder({ last_scan_at: '2026-12-18T10:00:00Z' }))).toBe(
			'TV · /srv/drop · checked 2h ago · with subfolders'
		);
		expect(folderSub(folder({ recursive: false, media_type: 'book' }))).toBe(
			'Books · /srv/drop · not checked yet'
		);
		vi.useRealTimers();
	});
});

describe('folderProblem', () => {
	it('is empty unless the folder is in error', () => expect(folderProblem(folder())).toBe(''));
	it('gives the server error', () =>
		expect(folderProblem(folder({ scan_status: 'error', scan_error: 'Permission denied' }))).toBe(
			'Permission denied'
		));
});

it('toListing maps the browse answer', () =>
	expect(
		toListing({
			current_path: '/srv',
			parent_path: '/',
			directories: [{ name: 'tv', path: '/srv/tv' }]
		})
	).toEqual({
		path: '/srv',
		parent: '/',
		folders: [{ name: 'tv', path: '/srv/tv' }]
	}));
