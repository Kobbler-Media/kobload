import { getLogSettings } from '#lib/api/logs.js';
import { must } from '#lib/api/load.js';

export async function load({ url }) {
	return { logging: await must(getLogSettings()), q: url.searchParams.get('q') ?? '' };
}
