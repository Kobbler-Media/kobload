import { listClients, listClientTypes } from '#lib/api/clients.js';
import { listDebridProviders } from '#lib/api/debrid.js';
import { listIndexers } from '#lib/api/indexers.js';
import { listApiKeys } from '#lib/api/keys.js';
import { maybe } from '#lib/api/load.js';
import { listQualityProfiles } from '#lib/api/quality.js';
import { listUsenetServers } from '#lib/api/usenet.js';
import type { PageLoad } from './$types';

const part = <T>(p: Promise<T>) => maybe(p).catch(() => undefined);

export const load: PageLoad = async () => {
	const [servers, debrid, clients, clientTypes, indexers, keys, profiles] = await Promise.all([
		part(listUsenetServers()),
		part(listDebridProviders()),
		part(listClients()),
		part(listClientTypes()),
		part(listIndexers()),
		part(listApiKeys()),
		part(listQualityProfiles())
	]);
	return {
		servers: servers ?? [],
		debrid: debrid ?? [],
		clients: clients ?? [],
		clientTypes: clientTypes ?? [],
		indexers: indexers ?? [],
		keys: keys ?? [],
		profiles: profiles ?? []
	};
};
