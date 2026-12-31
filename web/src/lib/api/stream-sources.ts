import { get, put } from './client.js';

export type When = 'always' | 'if_nothing' | 'with_above';

export type StreamSourceRow = {
	/** index, torrentio, zilean, eztv, usenet, or site:<indexer id> */
	source: string;
	on: boolean;
	when: When;
};

export type StreamSource = StreamSourceRow & {
	name: string;
	/** False for a site that is turned off as an indexer. */
	available: boolean;
};

export const streamSources = () => get<StreamSource[]>('/api/v1/admin/stream-sources');
/** An empty list goes back to the default. */
export const saveStreamSources = (rows: StreamSourceRow[]) =>
	put<StreamSource[]>('/api/v1/admin/stream-sources', rows);
