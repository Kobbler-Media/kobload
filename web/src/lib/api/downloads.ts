import { del, get, post } from './client.js';
import type {
	DownloadDetail,
	DownloadEvent,
	DownloadListItem,
	DownloadPage,
	DownloadView,
	Kind,
	PauseState,
	Story
} from './types.js';

export const DOWNLOADS_STREAM = '/api/v1/downloads/stream';

export type DownloadQuery = {
	view?: DownloadView;
	kind?: Kind;
	status?: string;
	search?: string;
	cursor?: string;
	limit?: number;
};

export const listDownloads = (q: DownloadQuery = {}) => get<DownloadPage>('/api/v1/downloads', q);
export const getDownload = (id: string) => get<DownloadDetail>(`/api/v1/downloads/${id}`);
export const getStory = (id: string) => get<Story>(`/api/v1/downloads/${id}/story`);
export const listEvents = (id: string) => get<DownloadEvent[]>(`/api/v1/downloads/${id}/events`);
export const removeDownload = (id: string, cancel = false) =>
	del<void>(`/api/v1/downloads/${id}`, { cancel });
/** Hides every finished or failed download; the listed protocols are also removed from their download app. */
export const clearFinished = (cancelProtocols: string[] = []) =>
	del<{ deleted: number }>('/api/v1/downloads', { cancel_protocols: cancelProtocols.join(',') });

export type ReingestResult = { success: boolean; message: string };
export const reingest = (id: string, callbackUrl?: string) =>
	post<ReingestResult>(
		`/api/v1/downloads/${id}/reingest`,
		callbackUrl ? { callback_url: callbackUrl } : {}
	);
export const rescan = (id: string) =>
	post<{ success: boolean; message: string; files_count: number }>(
		`/api/v1/downloads/${id}/rescan`
	);

export type GrabRequest = {
	source: string;
	protocol: string;
	name: string;
	download_url: string;
	/** Left out when nothing is waiting to hear about it, as for grabs from search. */
	callback_url?: string;
	metadata: Record<string, unknown>;
	release?: Record<string, unknown> | null;
	quality_profile_id?: string | null;
	media_kind?: string;
};
export const grab = (body: GrabRequest) =>
	post<{ id: string; status: string }>('/api/v1/downloads', body);

// GET /downloads/{id} leaves out the list row's client data, files and callback
// tracking, so the detail page finds its row in the list by name.
export async function findListItem(
	id: string,
	name?: string
): Promise<DownloadListItem | undefined> {
	const page = await listDownloads({ search: name, limit: 100 });
	return page.items.find((i) => i.id === id);
}

export const getPause = () => get<PauseState>('/api/v1/downloads/pause');
export const pauseAll = (opts: { until?: string } = {}) =>
	post<void>('/api/v1/downloads/pause', opts);
export const resumeAll = () => post<void>('/api/v1/downloads/resume');
export const pauseOne = (id: string) => post<void>(`/api/v1/downloads/${id}/pause`);
export const resumeOne = (id: string) => post<void>(`/api/v1/downloads/${id}/resume`);
