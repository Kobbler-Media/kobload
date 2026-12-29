import { del, get, post } from './client.js';

export type ApiKey = {
	id: string;
	name: string;
	last4?: string | null;
	last_used_at: string | null;
	created_at: string;
	revoked: boolean;
};

export const listApiKeys = () => get<ApiKey[]>('/api/v1/admin/api-keys');
export const createApiKey = (name: string) =>
	post<{ id: string; key: string }>('/api/v1/admin/api-keys', { name });
export const revokeApiKey = (id: string) => del<void>(`/api/v1/admin/api-keys/${id}`);
