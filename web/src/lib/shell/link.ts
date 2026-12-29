import { resolve } from '$app/paths';
import { page } from '$app/state';
import type { ResolvedPathname, RouteId, RouteParams } from '$app/types';

type StripGroups<S extends string> = S extends `${infer A}/(${string})${infer B}`
	? StripGroups<`${A}${B}`>
	: S;
type Bare = { [K in RouteId]: StripGroups<K> extends '' ? '/' : StripGroups<K> }[RouteId];
type IdOf<B extends Bare> = {
	[K in RouteId]: (StripGroups<K> extends '' ? '/' : StripGroups<K>) extends B ? K : never;
}[RouteId];

export type StaticRoute = { [K in Bare]: K extends `${string}[${string}` ? never : K }[Bare];
export type ParamRoute = Exclude<Bare, StaticRoute>;

type Query = Record<string, string | number | undefined>;

function withQuery(path: ResolvedPathname, query?: Query): ResolvedPathname {
	if (!query) return path;
	const qs = new URLSearchParams();
	for (const [k, v] of Object.entries(query)) if (v !== undefined && v !== '') qs.set(k, String(v));
	const s = qs.toString();
	// resolve() itself types a route with ?search as a ResolvedPathname.
	return s ? (`${path}?${s}` as ResolvedPathname) : path;
}

/** Base-path-aware href for a route without params, typed against the route
 *  manifest (layout groups left out), so a dead link fails svelte-check. */
export function link(id: StaticRoute, query?: Query): ResolvedPathname {
	return withQuery((resolve as (id: string) => ResolvedPathname)(id), query);
}

/** A link()/route() result with a #fragment. */
export function withHash(path: ResolvedPathname, hash: string): ResolvedPathname {
	return `${path}#${hash}` as ResolvedPathname;
}

/** A path in this app the API sent (Link.href and the like), with the base path applied. */
export function appPath(path: string): ResolvedPathname {
	return (resolve as (path: string) => ResolvedPathname)(path);
}

/** The current page without its ?search. */
export function currentPath(): ResolvedPathname {
	// The router's pathname already carries the base path.
	return page.url.pathname as ResolvedPathname;
}

/** As link(), for a route with params: route('/movies/[id]', { id }). */
export function route<B extends ParamRoute>(
	id: B,
	params: RouteParams<IdOf<B>>,
	query?: Query
): ResolvedPathname {
	return withQuery(
		(resolve as (id: string, p: Record<string, string>) => ResolvedPathname)(
			id,
			params as Record<string, string>
		),
		query
	);
}
