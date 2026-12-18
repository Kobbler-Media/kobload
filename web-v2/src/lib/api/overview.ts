import { get } from './client.js';
import type { Overview, SpeedRange } from './types.js';

export const OVERVIEW_STREAM = '/api/v1/overview/stream';

export const getOverview = (range?: SpeedRange) => get<Overview>('/api/v1/overview', { range });
