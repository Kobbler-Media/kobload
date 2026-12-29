import { findListItem, getDownload, getStory, listEvents } from '#lib/api/downloads.js';
import { maybe, must } from '#lib/api/load.js';
import { getWantDetail } from '#lib/api/wanted.js';
import type { DownloadDetail } from '#lib/api/types.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ params }) => {
	const [detail, story, events] = await Promise.all([
		must(getDownload(params.id)),
		maybe(getStory(params.id)),
		maybe(listEvents(params.id))
	]);
	const row = await findListItem(params.id, detail.name).catch(() => undefined);
	const download: DownloadDetail = { ...row, ...detail, speed: detail.speed };
	const { watch_pattern_source_system: source_system, watch_pattern_source_id: source_id } =
		download;
	const want =
		source_system && source_id
			? await getWantDetail({ source_system, source_id })
					.then((w) => w.pattern)
					.catch(() => undefined)
			: undefined;
	return { download, want, story, events: events ?? [] };
};
