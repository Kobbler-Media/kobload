/** Route id without layout groups: "/(app)/downloads/[id]" -> "/downloads/[id]". */
export function routePath(routeId: string | null): string {
	return (routeId ?? '/').replace(/\/\([^)]+\)/g, '') || '/';
}

/** Longest-prefix match, so /settings/sources lights Settings and / only lights Home. */
export function activeHref(path: string, hrefs: string[]): string | undefined {
	let best: string | undefined;
	for (const h of hrefs) {
		const hit = h === '/' ? path === '/' : path === h || path.startsWith(h + '/');
		if (hit && (!best || h.length > best.length)) best = h;
	}
	return best;
}
