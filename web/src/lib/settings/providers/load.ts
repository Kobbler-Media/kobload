import { listClients, listClientTypes } from '#lib/api/clients.js';
import { listDebridProviders } from '#lib/api/debrid.js';
import { listIndexerHandlers, listIndexers } from '#lib/api/indexers.js';
import { maybe, must } from '#lib/api/load.js';
import { listMediaTypes } from '#lib/api/media-types.js';
import { solver } from '#lib/api/solver.js';
import { torrentSettings, vpn } from '#lib/api/torrents.js';
import { listUsenetServers, usenetStatus, usenetTraffic } from '#lib/api/usenet.js';

export async function loadSources() {
	const [indexers, handlers, mediaTypes, checks] = await Promise.all([
		must(listIndexers()),
		maybe(listIndexerHandlers()),
		maybe(listMediaTypes()),
		maybe(solver())
	]);
	return { indexers, handlers: handlers ?? [], mediaTypes: mediaTypes ?? [], solver: checks };
}

export async function loadDownloaders() {
	const [servers, debrid, clients, clientTypes, status, traffic, torrents, tunnel] =
		await Promise.all([
			must(listUsenetServers()),
			must(listDebridProviders()),
			must(listClients()),
			maybe(listClientTypes()),
			maybe(usenetStatus()).catch(() => undefined),
			maybe(usenetTraffic()).catch(() => undefined),
			maybe(torrentSettings()),
			maybe(vpn())
		]);
	return {
		servers,
		debrid,
		clients,
		clientTypes: clientTypes ?? [],
		status,
		usage: traffic?.accounts ?? [],
		torrents,
		vpn: tunnel
	};
}

export type SourcesData = Awaited<ReturnType<typeof loadSources>>;
export type DownloadersData = Awaited<ReturnType<typeof loadDownloaders>>;
