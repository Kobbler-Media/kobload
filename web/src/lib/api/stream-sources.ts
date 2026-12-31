import { get, put } from './client.js';

export type StreamSource = {
	/** index, torrentio, zilean, eztv, usenet, or site:<indexer id> */
	source: string;
	name: string;
	/** Why it isn't asked: turned off as an indexer, or its Streaming setting is Never. */
	idle: 'disabled' | 'not_for_streams' | null;
};

/** The first group is always asked, each later one only if those before it found nothing. */
export type StreamSources = { groups: StreamSource[][]; off: StreamSource[] };

export type StreamGroups = { groups: string[][]; off: string[] };

export const streamSources = () => get<StreamSources>('/api/v1/admin/stream-sources');
/** No groups and nothing off goes back to the default. */
export const saveStreamSources = (body: StreamGroups) =>
	put<StreamSources>('/api/v1/admin/stream-sources', body);
