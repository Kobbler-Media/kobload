import { del, get, patch, post } from './client.js';

export type DownloadClient = {
	id: string;
	name: string;
	client_type: string;
	protocol: string;
	base_url: string;
	api_key: string | null;
	username: string | null;
	password: string | null;
	category: string | null;
	download_dir: string | null;
	is_default: boolean;
	delete_after_import: boolean;
	seed_ratio: number | null;
	seed_time_minutes: number | null;
	enabled: boolean;
	created_at: string;
	updated_at: string;
};

export type ClientInput = Omit<DownloadClient, 'id' | 'created_at' | 'updated_at'>;

export type ClientField = {
	name: string;
	label: string;
	field_type: 'text' | 'password' | 'number' | 'checkbox';
	placeholder?: string;
	required?: boolean;
};

export type ClientType = { id: string; name: string; protocol: string; fields: ClientField[] };

export const listClients = () => get<DownloadClient[]>('/api/v1/admin/download-clients');
export const listClientTypes = () => get<ClientType[]>('/api/v1/admin/download-client-types');
export const createClient = (body: ClientInput) =>
	post<void>('/api/v1/admin/download-clients', body);
export const updateClient = (id: string, body: Partial<ClientInput>) =>
	patch<void>(`/api/v1/admin/download-clients/${id}`, body);
export const deleteClient = (id: string) => del<void>(`/api/v1/admin/download-clients/${id}`);
export const testClient = (body: { client_type: string } & Record<string, unknown>) =>
	post<{ success: boolean; message: string }>('/api/v1/admin/download-clients/test', body);
export const testClientById = (id: string) =>
	post<{ success: boolean; message: string }>(`/api/v1/admin/download-clients/${id}/test`);
