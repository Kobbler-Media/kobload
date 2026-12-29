import { get } from './client.js';
import type { StreamDetail, StreamPage } from './types.js';

export type StreamSource = 'debrid' | 'usenet' | 'torrent';

export const STREAMS_STREAM = '/api/v1/streams/stream';

export const listStreams = (
	q: {
		before?: string;
		outcome?: 'played' | 'failed';
		source?: StreamSource;
		limit?: number;
	} = {}
) => get<StreamPage>('/api/v1/streams', q);
export const getStreamPlay = (id: string) => get<StreamDetail>(`/api/v1/streams/${id}`);
