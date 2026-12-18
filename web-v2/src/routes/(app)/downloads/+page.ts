import { listDownloads } from '#lib/api/downloads.js';
import { must } from '#lib/api/load.js';
import type { DownloadView, Kind } from '#lib/api/types.js';
import { readFilters } from '#lib/downloads/filters.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ url }) => {
	const filters = readFilters(url.searchParams);
	const page = await must(
		listDownloads({
			view: (filters.view || undefined) as DownloadView | undefined,
			kind: (filters.kind || undefined) as Kind | undefined,
			status: filters.status || undefined,
			search: filters.q || undefined,
			limit: 50
		})
	);
	return { filters, page };
};
