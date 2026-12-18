import { get } from './client.js';
import type { StreamDetail, StreamPage } from './types.js';

export const STREAMS_STREAM = '/api/v1/streams/stream';

export const listStreams = (
	q: {
		before?: string;
		outcome?: 'played' | 'failed';
		source?: 'debrid' | 'usenet';
		limit?: number;
	} = {}
) => get<StreamPage>('/api/v1/streams', q);
export const getStreamPlay = (id: string) => get<StreamDetail>(`/api/v1/streams/${id}`);
