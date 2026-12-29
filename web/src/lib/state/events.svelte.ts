import { backoffMs, streamUrl } from './stream.js';
import { readToken } from './token.js';

type Handler = (data: unknown) => void;

interface Conn {
	es: EventSource | null;
	handlers: Set<Handler>;
	attempt: number;
	retry?: ReturnType<typeof setTimeout>;
	downTimer?: ReturnType<typeof setTimeout>;
	down: boolean;
}

// Short blips are normal (deploys, proxy restarts); only an outage this long is worth a banner.
const DOWN_AFTER_MS = 10_000;

// eslint-disable-next-line svelte/prefer-svelte-reactivity -- connection bookkeeping, never read reactively
const conns = new Map<string, Conn>();
let downCount = $state(0);

/** True while any live stream has been failing for a while. */
export const liveUpdates = {
	get down() {
		return downCount > 0;
	}
};

function markDown(c: Conn, down: boolean) {
	if (down) {
		c.downTimer ??= setTimeout(() => {
			if (!c.down) downCount++;
			c.down = true;
		}, DOWN_AFTER_MS);
		return;
	}
	clearTimeout(c.downTimer);
	c.downTimer = undefined;
	if (c.down) downCount--;
	c.down = false;
}

function open(path: string, c: Conn) {
	const token = readToken();
	if (!token) return;
	const es = new EventSource(streamUrl(path, token));
	c.es = es;
	es.onopen = () => {
		c.attempt = 0;
		markDown(c, false);
	};
	es.onmessage = (e: MessageEvent<string>) => {
		let data: unknown;
		try {
			data = JSON.parse(e.data);
		} catch {
			return;
		}
		for (const h of c.handlers) h(data);
	};
	es.onerror = () => {
		markDown(c, true);
		// CONNECTING means the browser is already retrying; CLOSED (an error status) is ours to retry.
		if (es.readyState !== EventSource.CLOSED) return;
		es.close();
		c.es = null;
		c.retry = setTimeout(() => open(path, c), backoffMs(c.attempt++));
	};
}

function close(path: string, c: Conn) {
	clearTimeout(c.retry);
	markDown(c, false);
	c.es?.close();
	conns.delete(path);
}

/** One shared EventSource per path, reconnecting with backoff. Each event's JSON
 *  data goes to every handler; call the returned function to unsubscribe. */
export function subscribe(path: string, handler: Handler): () => void {
	let c = conns.get(path);
	if (!c) {
		// eslint-disable-next-line svelte/prefer-svelte-reactivity -- handler list, never read reactively
		c = { es: null, handlers: new Set(), attempt: 0, down: false };
		conns.set(path, c);
		open(path, c);
	}
	const conn = c;
	conn.handlers.add(handler);
	return () => {
		conn.handlers.delete(handler);
		if (!conn.handlers.size) close(path, conn);
	};
}

/** Drops every stream (sign out). */
export function closeAll() {
	for (const [path, c] of conns) close(path, c);
}
