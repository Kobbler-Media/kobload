import { get, post } from './client.js';
import type { CatalogEntry, CatalogKind, ConnectCheck, SabImportOffer } from './types.js';

export const getCatalog = (kind: CatalogKind) =>
	get<{ items: CatalogEntry[] }>('/api/v1/catalog', { kind });
export const checkConnection = (body: {
	kind: CatalogKind;
	catalog_id?: string;
	fields: Record<string, unknown>;
	existing_id?: string;
}) => post<ConnectCheck>('/api/v1/connect/check', body);
export const sabImportOffer = (clientId: string) =>
	post<SabImportOffer>('/api/v1/connect/import/sabnzbd', { client_id: clientId });
export const sabImport = (clientId: string, servers: { host: string; password: string }[]) =>
	post<{ created: number; errors?: string[] }>('/api/v1/connect/import/sabnzbd', {
		client_id: clientId,
		servers
	});
