import { apiFetch, ApiError, del, get, post, put } from './client.js';

export type DebridType =
	'real_debrid' | 'alldebrid' | 'premiumize' | 'torbox' | 'usenet' | 'torrent';

export type DebridProvider = {
	id: string;
	name: string;
	provider_type: DebridType | string;
	last4: string | null;
	enabled: boolean;
	priority: number;
	created_at: string;
	updated_at: string;
	account?: {
		premium: boolean | null;
		expires_at: string | null;
		checked_at: string | null;
		error?: string;
	};
};

export type DebridInput = {
	name: string;
	provider_type: string;
	api_key: string;
	enabled: boolean;
	priority: number;
};

export type DebridTestResult = {
	success: boolean;
	message: string;
	account?: {
		provider?: string;
		username?: string | null;
		expiration?: string | null;
		premium?: boolean;
		remaining_traffic?: string | null;
	};
};

export type HashIndexStats = { total: number; by_source: Record<string, number> };
export type HashImportSource = 'rarbg' | 'tpb' | 'dmm' | 'magnetdb' | 'all';

export const listDebridProviders = () => get<DebridProvider[]>('/api/v1/admin/debrid/providers');
export const createDebridProvider = (body: DebridInput) =>
	post<{ id: string }>('/api/v1/admin/debrid/providers', body);
export const updateDebridProvider = (id: string, body: Partial<DebridInput>) =>
	put<void>(`/api/v1/admin/debrid/providers/${id}`, body);
export const deleteDebridProvider = (id: string) =>
	del<void>(`/api/v1/admin/debrid/providers/${id}`);
export const testDebrid = (body: { provider_type: string; api_key: string }) =>
	post<DebridTestResult>('/api/v1/admin/debrid/providers/test', body);
export const testDebridById = (id: string) =>
	post<DebridTestResult>(`/api/v1/admin/debrid/providers/${id}/test`);
export const setupPublicTrackers = () =>
	post<{ created: number; skipped: number; details: string[] }>(
		'/api/v1/admin/debrid/setup-public-trackers'
	);

/** Whether the lists of YTS, EZTV and The Pirate Bay are read, added as sites or not. */
export type HashIndexSettings = { public_lists: boolean };

export const hashIndexSettings = () =>
	get<HashIndexSettings>('/api/v1/admin/debrid/hash-index/settings');
export const saveHashIndexSettings = (body: HashIndexSettings) =>
	put<HashIndexSettings>('/api/v1/admin/debrid/hash-index/settings', body);
export const hashIndexStats = () => get<HashIndexStats>('/api/v1/admin/debrid/hash-index/stats');
export const importHashIndex = (source: HashImportSource) =>
	post<{ job_id: string }>('/api/v1/admin/debrid/hash-index/import', { source });

/** Multipart, so it goes round request()'s JSON body. */
export async function bootstrapHashIndex(
	file: Blob
): Promise<{ job_id: string; file_size_mb: string }> {
	const form = new FormData();
	form.append('file', file);
	const res = await apiFetch('/api/v1/admin/debrid/hash-index/bootstrap', {
		method: 'POST',
		body: form
	});
	if (!res.ok) throw new ApiError(res.status, (await res.text().catch(() => '')) || res.statusText);
	return res.json();
}
