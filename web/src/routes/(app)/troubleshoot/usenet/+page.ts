import { listUsenetServers, usenetStatus, usenetTraffic } from '#lib/api/usenet.js';
import { must } from '#lib/api/load.js';
import type { Server } from '#lib/troubleshoot/engine.js';

export async function load() {
	const [status, servers, traffic] = await Promise.all([
		must(usenetStatus()),
		must(listUsenetServers()),
		must(usenetTraffic())
	]);
	return { status, servers: servers as Server[], traffic };
}
