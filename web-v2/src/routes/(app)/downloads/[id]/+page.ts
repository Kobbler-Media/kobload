import { findListItem, getDownload, getStory, listEvents } from '#lib/api/downloads.js';
import { maybe, must } from '#lib/api/load.js';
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
	return { download, story, events: events ?? [] };
};
