import { get, put } from './client.js';

export type Protocol = 'usenet' | 'torrent';
export type ProtocolDefaults = {
	protocol_priority: string[];
	protocol_delay_minutes: number | null;
};
export type UpgradeDefaults = { upgrade_window_hours: number };

export const getProtocolDefaults = () => get<ProtocolDefaults>('/api/v1/admin/protocol-defaults');
export const setProtocolDefaults = (body: ProtocolDefaults) =>
	put<void>('/api/v1/admin/protocol-defaults', body);
export const getUpgradeDefaults = () => get<UpgradeDefaults>('/api/v1/settings/upgrade-defaults');
export const setUpgradeDefaults = (body: UpgradeDefaults) =>
	put<void>('/api/v1/settings/upgrade-defaults', body);
