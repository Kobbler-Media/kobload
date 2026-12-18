import { get, post, put } from './client.js';

export type KoblemSettings = { service_url: string | null; enabled: boolean };
export type KoblemTest = { success: boolean; message: string; llama_server?: boolean };

export const getKoblemSettings = () => get<KoblemSettings>('/api/v1/settings/koblem');
export const saveKoblemSettings = (body: KoblemSettings) =>
	put<void>('/api/v1/settings/koblem', body);
export const testKoblem = (service_url: string) =>
	post<KoblemTest>('/api/v1/settings/koblem/test', { service_url });
