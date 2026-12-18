import type { DownloadView, Kind } from '#lib/api/types.js';

export type Filters = {
	view: DownloadView | '';
	kind: Kind | '';
	q: string;
	day: string;
	status: string;
};

const VIEWS = ['now', 'finished', 'problems'];
const KINDS = ['movie', 'tv', 'sport', 'book', 'audiobook', 'music', 'game', 'software', 'other'];

/** Every stored state, for the Advanced exact-state filter (v1's status filter). */
export const STATUSES = [
	'submitting',
	'pending',
	'queued',
	'downloading',
	'pending_retry',
	'seeding',
	'processing',
	'completed',
	'failed',
	'cancelled',
	'imported'
];

export function readFilters(p: URLSearchParams): Filters {
	const view = p.get('view') ?? '';
	const kind = p.get('kind') ?? '';
	const day = p.get('day') ?? '';
	const status = p.get('status') ?? '';
	return {
		view: (VIEWS.includes(view) ? view : '') as Filters['view'],
		kind: (KINDS.includes(kind) ? kind : '') as Filters['kind'],
		q: p.get('q') ?? '',
		day: /^\d{4}-\d{2}-\d{2}$/.test(day) ? day : '',
		status: STATUSES.includes(status) ? status : ''
	};
}

export const VIEW_OPTIONS = [
	{ value: '', label: 'All' },
	{ value: 'now', label: 'Now' },
	{ value: 'finished', label: 'Finished' },
	{ value: 'problems', label: 'Problems' }
];

export const KIND_OPTIONS = [
	{ value: '', label: 'Every kind' },
	{ value: 'tv', label: 'Shows' },
	{ value: 'movie', label: 'Movies' },
	{ value: 'sport', label: 'Sports' },
	{ value: 'book', label: 'Books' },
	{ value: 'audiobook', label: 'Audiobooks' }
];
