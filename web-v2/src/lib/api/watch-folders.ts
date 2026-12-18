import { del, get, patch, post } from './client.js';

export type FolderKind = 'book' | 'tv' | 'movie';

export type WatchFolder = {
	id: string;
	path: string;
	name: string;
	enabled: boolean;
	recursive: boolean;
	media_type: FolderKind;
	callback_url: string;
	auth_token: string | null;
	scan_status: 'idle' | 'scanning' | 'error';
	scan_error: string | null;
	error_count: number;
	next_retry_at: string | null;
	last_scan_at: string | null;
	created_at: string;
	updated_at: string;
};

export type WatchFolderInput = {
	path: string;
	name: string;
	enabled: boolean;
	recursive: boolean;
	media_type: FolderKind;
	callback_url: string;
	/** Left out on edit to keep the saved one. */
	auth_token?: string | null;
};

export type BrowseResult = {
	current_path: string;
	parent_path: string | null;
	directories: { name: string; path: string }[];
};

export const listWatchFolders = () => get<WatchFolder[]>('/api/v1/watch-directories');
export const createWatchFolder = (body: WatchFolderInput) =>
	post<WatchFolder>('/api/v1/watch-directories', body);
export const updateWatchFolder = (id: string, body: Partial<WatchFolderInput>) =>
	patch<void>(`/api/v1/watch-directories/${id}`, body);
export const deleteWatchFolder = (id: string) => del<void>(`/api/v1/watch-directories/${id}`);
export const scanWatchFolder = (id: string) => post<void>(`/api/v1/watch-directories/${id}/scan`);
export const retryWatchFolder = (id: string) => post<void>(`/api/v1/watch-directories/${id}/retry`);
export const browseFolders = (path?: string) =>
	get<BrowseResult>('/api/v1/filesystem/browse', { path });
