import { readToken, writeToken } from '#lib/state/token.js';

/** The server answered with an error status. */
export class ApiError extends Error {
	constructor(
		public status: number,
		message: string
	) {
		super(message);
		this.name = 'ApiError';
	}
}

/** The request never got an answer: the API or the proxy in front of it is down. */
export class NetworkError extends Error {
	constructor(message = "Can't reach the kobload server.") {
		super(message);
		this.name = 'NetworkError';
	}
}

/** A proxy in front of a stopped API answers 502/503/504, which must read as down, not as an answer. */
export function isUnreachable(e: unknown): boolean {
	return e instanceof NetworkError || (e instanceof ApiError && e.status >= 502 && e.status <= 504);
}

let onUnauthorized: (() => void) | null = null;

export function setUnauthorizedHandler(fn: (() => void) | null): void {
	onUnauthorized = fn;
}

export type Query = Record<string, string | number | boolean | undefined | null>;

export function withQuery(path: string, query?: Query): string {
	if (!query) return path;
	const qs = new URLSearchParams();
	for (const [k, v] of Object.entries(query))
		if (v !== undefined && v !== null && v !== '') qs.set(k, String(v));
	const s = qs.toString();
	return s ? `${path}?${s}` : path;
}

async function errorMessage(res: Response): Promise<string> {
	const text = (await res.text().catch(() => '')).trim();
	try {
		const body = JSON.parse(text) as { message?: unknown; error?: unknown };
		const msg =
			typeof body.message === 'string'
				? body.message
				: typeof body.error === 'string'
					? body.error
					: '';
		if (msg.trim()) return msg.trim();
	} catch {
		if (text) return text;
	}
	return res.statusText || `Request failed: ${res.status}`;
}

/** fetch() with the bearer token. A 401 clears the token: the session is gone. */
export async function apiFetch(path: string, init: RequestInit = {}): Promise<Response> {
	const token = readToken();
	const headers = new Headers(init.headers);
	if (token) headers.set('Authorization', `Bearer ${token}`);
	let res: Response;
	try {
		res = await fetch(path, { ...init, headers });
	} catch (e) {
		if (e instanceof DOMException && e.name === 'AbortError') throw e;
		throw new NetworkError();
	}
	if (res.status === 401 && token) {
		writeToken(null);
		onUnauthorized?.();
	}
	return res;
}

export async function request<T>(
	path: string,
	init: RequestInit & { json?: unknown } = {}
): Promise<T> {
	const { json, ...rest } = init;
	const headers = new Headers(rest.headers);
	if (json !== undefined) headers.set('Content-Type', 'application/json');
	const res = await apiFetch(path, {
		...rest,
		headers,
		body: json !== undefined ? JSON.stringify(json) : rest.body
	});
	if (!res.ok) throw new ApiError(res.status, await errorMessage(res));
	if (res.status === 204) return undefined as T;
	const text = await res.text();
	return (text ? JSON.parse(text) : undefined) as T;
}

export const get = <T>(path: string, query?: Query, signal?: AbortSignal) =>
	request<T>(withQuery(path, query), { signal });
export const post = <T>(path: string, json?: unknown) =>
	request<T>(path, { method: 'POST', json: json ?? {} });
export const put = <T>(path: string, json: unknown) => request<T>(path, { method: 'PUT', json });
export const patch = <T>(path: string, json: unknown) =>
	request<T>(path, { method: 'PATCH', json });
export const del = <T>(path: string, query?: Query) =>
	request<T>(withQuery(path, query), { method: 'DELETE' });
