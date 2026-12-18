import type { CatalogEntry } from '#lib/api/types.js';
import type { Check, Provider } from '@koblibs/ui';

/** An old-style {success, message} test as one tick. */
export function testTicks(
	r: { success: boolean; message: string },
	okTitle = 'It answered'
): Check[] {
	return [
		{
			state: r.success ? 'ok' : 'err',
			title: r.success ? okTitle : "That didn't work",
			body: r.message || undefined
		}
	];
}

/** The catalogue as ProviderGrid tiles: the network says the most about a usenet account,
 *  public or private about a torrent site. */
export function catalogTiles(items: CatalogEntry[]): Provider[] {
	return items.map((e) => ({
		id: e.id,
		name: e.name,
		sub: e.network
			? `${e.network} network`
			: e.access
				? cap(e.access)
				: e.kind === 'indexer'
					? 'Usenet index'
					: undefined
	}));
}

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1).replace(/-/g, ' ');

export function matches(e: CatalogEntry, q: string): boolean {
	const t = q.trim().toLowerCase();
	if (!t) return true;
	return [e.name, e.network, e.access, e.id].some((x) => x?.toLowerCase().includes(t));
}

/** Show the top of a long list (hundreds of torrent sites) until a search narrows it. */
export function shortlist(
	items: CatalogEntry[],
	q: string,
	max = 11
): { shown: CatalogEntry[]; more: number } {
	const hits = items.filter((e) => matches(e, q));
	return { shown: hits.slice(0, max), more: Math.max(0, hits.length - max) };
}

/** "Filled in for Newsgroup Ninja": the facts kobload supplied, in words. */
export function filledIn(e: CatalogEntry): [string, string][] {
	const p = e.prefill;
	const out: [string, string][] = [];
	if (typeof p.host === 'string')
		out.push(['Server', `${p.host}, port ${p.port ?? 563}${p.tls === false ? '' : ', encrypted'}`]);
	if (typeof p.base_url === 'string') out.push(['Address', p.base_url]);
	if (e.network) out.push(['Network', e.network]);
	if (e.limits?.connections)
		out.push([
			'Connections',
			`Up to ${e.limits.connections} on the biggest plan. We lower it if the server turns one away.`
		]);
	if (e.limits?.api_daily)
		out.push(['Searches a day', `${e.limits.api_daily.toLocaleString()} on your plan`]);
	if (typeof p.retention_days === 'number')
		out.push(['Keeps posts for', `${p.retention_days.toLocaleString()} days`]);
	return out;
}

/** Every "needs" field typed in: worth asking the server to check. */
export const needsFilled = (needs: CatalogEntry['needs'], value: (key: string) => string) =>
	needs.every((n) => value(n.key).trim() !== '');
