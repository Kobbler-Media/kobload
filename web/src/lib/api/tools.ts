import { del, get, post } from './client.js';

export type DevSnapshot = {
	exists: boolean;
	size: number | null;
	created_at: string | null;
	dev_mode: boolean;
	koblem_enabled: boolean;
};

export type ParsedMedia = { type: string } & Record<string, unknown>;

export type Interpreted = {
	input: string;
	parsed: {
		title: string;
		media: ParsedMedia;
		quality: Record<string, unknown>;
		release_group?: string;
		confidence: number;
	};
};

export const updateDefinitions = () =>
	post<{ downloaded: number; total: number }>('/api/v1/admin/definitions/update');

export const getDevSnapshot = () => get<DevSnapshot>('/api/v1/admin/dev/snapshot');
export const saveDevSnapshot = () =>
	post<{ success: boolean; message: string; table_count: number }>(
		'/api/v1/admin/dev/snapshot/save'
	);
export const deleteDevSnapshot = () => del<void>('/api/v1/admin/dev/snapshot');

export const interpret = (name: string, mediaKind = 'misc') =>
	post<Interpreted>('/api/v1/interpret', { name, media_kind: mediaKind });
