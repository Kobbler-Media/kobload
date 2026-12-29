import { get, post, put } from './client.js';

/** The helper that gets past Cloudflare browser checks. */
export type Solver = { address: string | null };

export const solver = () => get<Solver>('/api/v1/admin/solver');
export const saveSolver = (body: Solver) => put<Solver>('/api/v1/admin/solver', body);
export const testSolver = () =>
	post<{ success: boolean; message: string }>('/api/v1/admin/solver/test');
