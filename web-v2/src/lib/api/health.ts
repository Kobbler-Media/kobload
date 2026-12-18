import { apiFetch, ApiError, get, post } from './client.js';
import type { Health } from './types.js';

export const getHealth = () => get<Health>('/api/v1/health');
export const runFix = (action: string) =>
	post<{ ok: boolean; message?: string }>('/api/v1/health/fix', { action });

export async function diagnosticsBundle(): Promise<Blob> {
	const res = await apiFetch('/api/v1/diagnostics/bundle');
	if (!res.ok) throw new ApiError(res.status, res.statusText || 'Could not make the bug report.');
	return res.blob();
}
