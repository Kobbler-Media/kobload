import { maybe } from '#lib/api/load.js';
import { listStreams } from '#lib/api/streams.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ url }) => {
	const o = url.searchParams.get('outcome');
	const s = url.searchParams.get('source');
	const outcome = o === 'played' || o === 'failed' ? o : undefined;
	const source = s === 'debrid' || s === 'usenet' || s === 'torrent' ? s : undefined;
	const page = await maybe(listStreams({ outcome, source, limit: 50 }));
	return { outcome: outcome ?? '', source: source ?? '', page };
};
