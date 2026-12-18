import { describe, expect, it } from 'vitest';
import {
	changedDefaults,
	mediaTypeSummary,
	typeOrderOf,
	typeOrderPatch,
	typeOrderToPriority,
	type MediaTypeRow
} from './media-types.js';

const row = (over: Partial<MediaTypeRow> = {}): MediaTypeRow => ({
	id: 'm',
	key: 'tv',
	name: 'TV',
	protocol_priority: [],
	protocol_delay_minutes: null,
	created_at: '',
	updated_at: '',
	defaults: [],
	...over
});
const handlers = [
	{ id: 'newznab', name: 'Newznab' },
	{ id: 'torznab', name: 'Torznab' }
];

describe('mediaTypeSummary', () => {
	it('lists categories per handler and the order', () =>
		expect(
			mediaTypeSummary(
				row({
					protocol_priority: ['usenet', 'torrent'],
					protocol_delay_minutes: 150,
					defaults: [
						{
							id: '1',
							handler_type: 'newznab',
							media_type_id: 'm',
							category_ids: ['5000', '5030']
						},
						{ id: '2', handler_type: 'torznab', media_type_id: 'm', category_ids: [] }
					]
				}),
				handlers
			)
		).toBe('Newznab 5000, 5030 · usenet first, torrents after 2h 30m'));
	it('says when it follows the main order', () =>
		expect(mediaTypeSummary(row(), handlers)).toBe('follows the main order'));
	it('falls back to the handler id', () =>
		expect(
			mediaTypeSummary(
				row({
					defaults: [{ id: '1', handler_type: 'mam', media_type_id: 'm', category_ids: ['13'] }]
				}),
				handlers
			)
		).toBe('mam 13 · follows the main order'));
});

describe('type order', () => {
	it.each([
		[['usenet', 'torrent'], 'usenet'],
		[['torrent'], 'torrent'],
		[[], 'main']
	])('%j is %s', (p, want) => expect(typeOrderOf(p)).toBe(want));
	it('main clears the override', () => expect(typeOrderToPriority('main')).toEqual([]));
	it.each([
		['usenet', '90', { protocol_priority: ['usenet', 'torrent'], protocol_delay_minutes: 90 }],
		['torrent', '', { protocol_priority: ['torrent', 'usenet'], protocol_delay_minutes: null }],
		['main', '90', { protocol_priority: [], protocol_delay_minutes: null }]
	] as const)('%s with delay %j patches %j', (o, d, want) =>
		expect(typeOrderPatch(o, d)).toEqual(want)
	);
});

describe('changedDefaults', () => {
	it('keeps only handlers whose list changed, including new ones', () =>
		expect(
			changedDefaults(
				[{ id: '1', handler_type: 'newznab', media_type_id: 'm', category_ids: ['5000'] }],
				{
					newznab: ['5000'],
					torznab: ['5000'],
					cardigann: []
				}
			)
		).toEqual([{ handler_type: 'torznab', category_ids: ['5000'] }]));
	it('notices a cleared list', () =>
		expect(
			changedDefaults(
				[{ id: '1', handler_type: 'newznab', media_type_id: 'm', category_ids: ['5000'] }],
				{ newznab: [] }
			)
		).toEqual([{ handler_type: 'newznab', category_ids: [] }]));
});
