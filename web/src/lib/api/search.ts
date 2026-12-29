import { post } from './client.js';

/** One scored release from POST /search-and-download (ProcessedReleaseDto). */
export type ReleaseResult = {
	guid: string;
	title: string;
	size: number;
	indexer: string;
	protocol: string;
	download_url?: string;
	magnet_url?: string;
	info_url?: string;
	publish_date?: string;
	indexer_source_id?: string;
	decision: string;
	match_score?: number;
	quality_score?: number;
	/** 0 to about 2: match plus quality plus tie-breakers. */
	total_score?: number;
	quality?: Record<string, unknown>;
};

export type SearchResponse = {
	download_id: string | null;
	selected_release: ReleaseResult | null;
	results: ReleaseResult[];
};

export type SearchRequest = {
	patterns: string[];
	media_type?: string;
	media_want?: Record<string, unknown>;
	auto_download: false;
	min_score?: number;
};

export const searchReleases = (body: SearchRequest) =>
	post<SearchResponse>('/api/v1/search-and-download', body);
