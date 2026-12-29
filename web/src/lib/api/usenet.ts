import { del, get, post, put } from './client.js';
import type { SpeedRange, UsenetStatus, UsenetTraffic } from './types.js';

export type IpPreference = 'any' | 'v4' | 'v6';

export type UsenetServer = {
	id: string;
	name: string;
	host: string;
	port: number;
	tls: boolean;
	verify_cert: boolean;
	ip_preference: IpPreference;
	connections: number;
	priority: number;
	backbone: string | null;
	retention_days: number | null;
	expires_on: string | null;
	quota_bytes: number | null;
	username: string;
	has_password: boolean;
	account_connection_cap: number | null;
	effective_connections: number | null;
	enabled: boolean;
	created_at: string;
	updated_at: string;
};

export type UsenetServerInput = Omit<
	UsenetServer,
	'id' | 'has_password' | 'effective_connections' | 'created_at' | 'updated_at'
> & {
	password?: string | null;
};

export const usenetStatus = (signal?: AbortSignal) =>
	get<UsenetStatus>('/api/v1/admin/usenet/status', undefined, signal);
export const usenetTraffic = (range?: SpeedRange) =>
	get<UsenetTraffic>('/api/v1/admin/usenet/traffic', { range });
export const listUsenetServers = () => get<UsenetServer[]>('/api/v1/admin/usenet/servers');
export const createUsenetServer = (body: UsenetServerInput) =>
	post<{ id: string }>('/api/v1/admin/usenet/servers', body);
export const updateUsenetServer = (id: string, body: UsenetServerInput) =>
	put<void>(`/api/v1/admin/usenet/servers/${id}`, body);
export const deleteUsenetServer = (id: string) => del<void>(`/api/v1/admin/usenet/servers/${id}`);
/** Tests unsaved values; storedId lets the server fill in the saved password. */
export const testUsenetServer = (body: UsenetServerInput, storedId?: string) =>
	post<{ success: boolean; message: string }>('/api/v1/admin/usenet/servers/test', {
		...body,
		id: storedId ?? null
	});
export const testUsenetServerById = (id: string) =>
	post<{ success: boolean; message: string }>(`/api/v1/admin/usenet/servers/${id}/test`);
