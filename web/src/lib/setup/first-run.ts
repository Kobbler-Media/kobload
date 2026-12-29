import { listClients } from '#lib/api/clients.js';
import { listDebridProviders } from '#lib/api/debrid.js';
import { listIndexers } from '#lib/api/indexers.js';
import { listUsenetServers } from '#lib/api/usenet.js';

const KEY = 'kobload-setup-offered';

export type Configured = { indexers: number; clients: number; debrid: number; servers: number };
type Store = Pick<Storage, 'getItem' | 'setItem'>;

function browserStore(): Store | undefined {
	try {
		return localStorage;
	} catch {
		return undefined;
	}
}

export const setupOffered = (store = browserStore()) => !store || store.getItem(KEY) !== null;

/** Whether Home should send this browser to /setup: only once, and only on a server with nothing set up. */
export function offerSetup(c: Configured | undefined, store = browserStore()): boolean {
	if (!c || !store || setupOffered(store)) return false;
	if (c.indexers + c.clients + c.debrid + c.servers > 0) return false;
	store.setItem(KEY, new Date().toISOString());
	return true;
}

/** What the server has set up; undefined when any list can't be read, so a hiccup never sends anyone to setup. */
export async function configured(): Promise<Configured | undefined> {
	try {
		const [indexers, clients, debrid, servers] = await Promise.all([
			listIndexers(),
			listClients(),
			listDebridProviders(),
			listUsenetServers()
		]);
		return {
			indexers: indexers.length,
			clients: clients.length,
			debrid: debrid.length,
			servers: servers.length
		};
	} catch {
		return undefined;
	}
}
