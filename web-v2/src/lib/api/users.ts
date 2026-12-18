import { del, get, patch, post } from './client.js';

export type User = { id: string; email: string; created_at: string };

export const listUsers = () => get<User[]>('/api/v1/admin/users');
export const createUser = (body: { email: string; password: string }) =>
	post<{ user_id: string }>('/api/v1/admin/users', body);
export const updateUser = (id: string, body: { email?: string; password?: string }) =>
	patch<{ user_id: string; email: string }>(`/api/v1/admin/users/${id}`, body);
export const deleteUser = (id: string) => del<void>(`/api/v1/admin/users/${id}`);
