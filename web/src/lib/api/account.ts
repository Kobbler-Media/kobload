import { get, post, put } from './client.js';
import type { Me, Preferences } from './types.js';

export const getMe = () => get<Me>('/api/v1/admin/me');
export const savePreferences = (prefs: Partial<Preferences>) =>
	put<{ preferences: Preferences }>('/api/v1/admin/me/preferences', prefs);
export const logout = () => post<void>('/api/v1/admin/logout');
export const logoutEverywhere = () => post<void>('/api/v1/admin/logout-everywhere');
