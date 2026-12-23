import { get, post, put } from './client.js';

export type StreamWith = 'engine' | 'transmission_for_private' | 'transmission';

export type TorrentSettings = {
	stream_with: StreamWith;
	/** Downloads from public sites go to Transmission instead of the built-in engine. */
	streaming_only: boolean;
	index_downloads: boolean;
	download_limit_bps: number | null;
	upload_limit_bps: number | null;
	seed_ratio: number | null;
	seed_minutes: number | null;
	keep_days: number;
	trackers: string[];
};

export type Vpn = {
	configured: boolean;
	endpoint: string | null;
	listen_port: number | null;
	indexers: boolean;
	debrid: boolean;
	engine: 'not_configured' | 'unavailable' | 'available';
	status?: { configured: boolean; connected: boolean; reason?: string | null };
};

export type VpnInput = {
	/** Left out keeps the saved file, null removes it. */
	wireguard?: string | null;
	listen_port: number | null;
	indexers: boolean;
	debrid: boolean;
};

export const torrentSettings = () => get<TorrentSettings>('/api/v1/admin/torrents/settings');
export const saveTorrentSettings = (body: TorrentSettings) =>
	put<TorrentSettings>('/api/v1/admin/torrents/settings', body);

export const vpn = () => get<Vpn>('/api/v1/admin/vpn');
export const saveVpn = (body: VpnInput) => put<Vpn>('/api/v1/admin/vpn', body);
export const testVpn = () => post<{ success: boolean; message: string }>('/api/v1/admin/vpn/test');
