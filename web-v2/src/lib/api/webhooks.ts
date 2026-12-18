import { del, get, post, put } from './client.js';

export const WEBHOOK_EVENTS = [
	'download.created',
	'download.started',
	'download.completed',
	'download.failed',
	'download.cancelled'
] as const;

export type Webhook = {
	id: string;
	url: string;
	events: string[];
	enabled: boolean;
	created_at: string;
	updated_at: string;
};

export const listWebhooks = () => get<Webhook[]>('/api/v1/admin/webhooks');
export const createWebhook = (body: { url: string; secret?: string; events: string[] }) =>
	post<Webhook>('/api/v1/admin/webhooks', body);
export const updateWebhook = (
	id: string,
	body: { url?: string; secret?: string | null; events?: string[]; enabled?: boolean }
) => put<void>(`/api/v1/admin/webhooks/${id}`, body);
export const deleteWebhook = (id: string) => del<void>(`/api/v1/admin/webhooks/${id}`);
