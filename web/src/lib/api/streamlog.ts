import { del, get } from './client.js';

export const STREAM_ATTEMPTS_STREAM = '/api/v1/stream-attempts/stream';

export type StreamAttempt = {
	id: string;
	provider_id: string;
	provider_name: string;
	search_id: string | null;
	origin: 'play' | 'warm';
	release_key: string;
	file_id: number | null;
	release_title: string | null;
	file_name: string | null;
	status: string;
	cached: boolean | null;
	progress: number | null;
	speed: number | null;
	torrent_id: string | null;
	error: string | null;
	created_at: string;
	updated_at: string;
	ready_at: string | null;
};

export type StreamOption = {
	rank: number;
	release_key: string | null;
	file_id: number | null;
	release_title: string;
	size: number;
	indexer: string;
	source_type: string;
	group: string | null;
	availability: string | null;
	total_score: number;
	why: string[];
};

export type StreamSearch = {
	id: string;
	title: string;
	options: StreamOption[];
	created_at: string;
};

/** A search with the attempts on its releases, or an attempt no search listed. */
export type StreamGroup = { id: string; search: StreamSearch | null; attempts: StreamAttempt[] };

export type AttemptEvent = { id: string; event_type: string; message: string; created_at: string };

export type AttemptStreamEvent =
	| { type: 'snapshot'; attempts: StreamAttempt[] }
	| { type: 'created' | 'updated'; attempt: StreamAttempt }
	| { type: 'search'; search: StreamSearch };

export const listStreamGroups = (q: { search?: string; before?: string; limit?: number } = {}) =>
	get<StreamGroup[]>('/api/v1/stream-searches', q);
export const attemptEvents = (id: string) =>
	get<AttemptEvent[]>(`/api/v1/stream-attempts/${id}/events`);
export const clearStreamLog = () => del<{ deleted: number }>('/api/v1/stream-attempts');
