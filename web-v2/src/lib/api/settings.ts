import { get } from './client.js';
import type { SettingsSummary } from './types.js';

export const settingsSummary = () => get<SettingsSummary>('/api/v1/settings/summary');
