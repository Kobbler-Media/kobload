import { error } from '@sveltejs/kit';
import { ApiError } from './client.js';

/** For +page.ts loads: API failures become SvelteKit errors so the root error
 *  page renders them, instead of a page drawing half-empty. */
export async function must<T>(p: Promise<T>): Promise<T> {
	try {
		return await p;
	} catch (e) {
		if (e instanceof ApiError) error(e.status, e.message);
		error(503, "Can't reach the kobload server.");
	}
}

/** Data a screen can do without: 404 means "not available" (none, or an endpoint
 *  not built yet), anything else still fails. */
export async function maybe<T>(p: Promise<T>): Promise<T | undefined> {
	try {
		return await p;
	} catch (e) {
		if (e instanceof ApiError && e.status === 404) return undefined;
		throw e;
	}
}
