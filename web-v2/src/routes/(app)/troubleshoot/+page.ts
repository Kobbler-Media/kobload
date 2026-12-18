import { getLogSettings } from '#lib/api/logs.js';
import { maybe, must } from '#lib/api/load.js';
import { getDevSnapshot } from '#lib/api/tools.js';
import { loadHealth } from '#lib/troubleshoot/loadHealth.js';

export async function load() {
	const [health, logging, dev] = await Promise.all([
		loadHealth(),
		must(getLogSettings()),
		maybe(getDevSnapshot()).catch(() => undefined)
	]);
	return { health, logging, devMode: !!dev?.dev_mode };
}
