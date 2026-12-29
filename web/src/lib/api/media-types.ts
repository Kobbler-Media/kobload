import { get, patch, post } from './client.js';

export type MediaType = {
	id: string;
	key: string;
	name: string;
	protocol_priority: string[];
	protocol_delay_minutes: number | null;
	created_at: string;
	updated_at: string;
};

export type HandlerDefault = {
	id: string;
	handler_type: string;
	media_type_id: string;
	category_ids: string[];
};
export const listMediaTypes = () => get<MediaType[]>('/api/v1/media-types');
export const updateMediaType = (
	id: string,
	body: { name?: string; protocol_priority?: string[]; protocol_delay_minutes?: number | null }
) => patch<void>(`/api/v1/media-types/${id}`, body);
export const listHandlerDefaults = (id: string) =>
	get<HandlerDefault[]>(`/api/v1/media-types/${id}/defaults`);
export const saveHandlerDefault = (
	id: string,
	body: { handler_type: string; category_ids: string[] }
) => post<void>(`/api/v1/media-types/${id}/defaults`, body);
