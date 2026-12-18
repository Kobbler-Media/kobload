import { get } from './client.js';

export const natsInfo = () => get<{ connected: boolean }>('/api/v1/nats/info');
