import type { Look } from '#lib/api/types.js';

// Read by web/nginx.conf, which serves the classic app or this one per browser.
const COOKIE = 'kobload_ui';

export function lookCookie(look: Look): string {
	return `${COOKIE}=${look}; path=/; max-age=31536000; samesite=lax`;
}

/** What nginx serves for this cookie header: anything but v2 is the classic app. */
export function cookieLook(cookies: string): Look {
	const value = cookies
		.split(';')
		.map((c) => c.trim().split('='))
		.find(([k]) => k === COOKIE)?.[1];
	return value === 'v2' ? 'v2' : 'classic';
}

/** The server preference wins over a stale cookie; no preference (older API) leaves it alone. */
export function lookToApply(server: Look | undefined, cookies: string): Look | null {
	return server && server !== cookieLook(cookies) ? server : null;
}
