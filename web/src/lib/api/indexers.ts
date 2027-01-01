import { del, get, post, put } from './client.js';

export type IndexerSource = {
	id: string;
	name: string;
	handler_type: string;
	handler_config: Record<string, unknown>;
	category_ids: number[] | null;
	media_type_ids: string[];
	enabled: boolean;
	last_check_at: string | null;
	last_error: string | null;
	priority: number;
	last_success_at: string | null;
	last_failure_at: string | null;
	consecutive_failures: number;
	health_status: 'auth_failed' | 'healthy' | 'degraded' | 'unhealthy' | string;
	auth_failed_at: string | null;
	seed_ratio: number | null;
	seed_time_minutes: number | null;
	rate_limited_until?: string | null;
	capabilities: Record<string, unknown> | null;
	caps_fetched_at: string | null;
	api_limit_daily: number | null;
	api_calls_today: number;
	search_mode: SearchMode;
	auto_throttle: boolean;
	debrid_mode: DebridMode;
	/** What its feed says the tracker is. */
	tracker_access: TrackerAccess | null;
	/** The download app that takes its releases; null lets kobload pick. */
	download_client_id: string | null;
	/** The built-in engine fetches its torrents without the VPN, if the site is private. */
	skip_vpn: boolean;
	created_at: string;
};

export type SearchMode = 'full' | 'rss_only' | 'backlog_only';
export type DebridMode = 'never' | 'always' | 'both';
export type TrackerAccess = 'public' | 'private';

export type IndexerInput = {
	name: string;
	handler_type: string;
	handler_config: Record<string, unknown>;
	category_ids: number[] | null;
	media_type_ids?: string[];
	enabled: boolean;
	priority: number;
	seed_ratio: number | null;
	seed_time_minutes: number | null;
	search_mode: SearchMode;
	debrid_mode: DebridMode;
	auto_throttle: boolean;
	api_limit_daily: number | null;
	download_client_id: string | null;
	skip_vpn: boolean;
};

export type HandlerField = {
	name: string;
	label: string;
	type: string;
	required?: boolean;
	placeholder?: string;
	default?: unknown;
	options?: Record<string, string>;
	help?: string;
	help_url?: string;
};

export type IndexerHandler = {
	id: string;
	name: string;
	config_schema: { fields?: HandlerField[] };
};

export type DefinitionSetting = {
	name: string;
	setting_type: string;
	label: string | null;
	default: string | null;
	options: Record<string, string> | null;
	info_description: string | null;
};

export type Definition = {
	name: string;
	description: string;
	site_type: string | null;
	language: string | null;
	links: string[];
	settings: DefinitionSetting[];
};

export type TestResult = { success: boolean; message: string };

export type MigrationStatus =
	| { type: 'will_create' }
	| { type: 'already_exists' }
	| { type: 'unsupported'; reason: string }
	| { type: 'missing_fields'; fields: string[] };

export type MigrationItem = {
	prowlarr_id: number;
	name: string;
	handler_type: string;
	handler_config: Record<string, unknown> | null;
	category_ids: number[];
	protocol: string;
	supports_rss: boolean;
	supports_search: boolean;
	status: MigrationStatus;
	existing_source_id: string | null;
	existing_source_name: string | null;
};

export type MigrationClientMatch = {
	prowlarr_name: string;
	prowlarr_implementation: string;
	prowlarr_protocol: string;
	kobload_client_id: string | null;
	kobload_client_name: string | null;
	match_status: 'matched' | 'no_match';
};

export type MigrationPreview = {
	indexers: MigrationItem[];
	download_clients: MigrationClientMatch[];
};
export type MigrationConfirmItem = Pick<
	MigrationItem,
	'prowlarr_id' | 'name' | 'handler_type' | 'category_ids'
> & {
	handler_config: Record<string, unknown>;
};

export const listIndexers = () => get<IndexerSource[]>('/api/v1/indexer-sources');
export const createIndexer = (body: IndexerInput) =>
	post<IndexerSource>('/api/v1/indexer-sources', body);
export const updateIndexer = (id: string, body: IndexerInput) =>
	put<IndexerSource>(`/api/v1/indexer-sources/${id}`, body);
export const deleteIndexer = (id: string) => del<void>(`/api/v1/indexer-sources/${id}`);
export const checkIndexer = (id: string) =>
	post<{ status: string }>(`/api/v1/indexer-sources/${id}/check`);
export const resetIndexerHealth = (id: string) =>
	post<void>(`/api/v1/indexer-sources/${id}/reset-health`);
export const syncProwlarr = () =>
	post<{ created: number; updated: number; disabled: number; indexers: string[] }>(
		'/api/v1/indexer-sources/sync-prowlarr'
	);
export const previewMigration = (prowlarrSourceId: string) =>
	post<MigrationPreview>('/api/v1/indexer-sources/migrate/preview', {
		prowlarr_source_id: prowlarrSourceId
	});
export const confirmMigration = (prowlarrSourceId: string, items: MigrationConfirmItem[]) =>
	post<{ created: number; errors: string[] }>('/api/v1/indexer-sources/migrate/confirm', {
		prowlarr_source_id: prowlarrSourceId,
		items
	});

export const listIndexerHandlers = () => get<IndexerHandler[]>('/api/v1/admin/indexer-handlers');
export const listDefinitions = () => get<Definition[]>('/api/v1/admin/definitions');
export const testProwlarr = (body: { base_url: string; api_key: string }) =>
	post<TestResult>('/api/v1/admin/test-prowlarr', body);
export const testIndexer = (handlerType: string, handlerConfig: Record<string, unknown>) =>
	post<TestResult>('/api/v1/admin/test-indexer', {
		handler_type: handlerType,
		handler_config: handlerConfig
	});
