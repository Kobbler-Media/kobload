import { error } from '@sveltejs/kit';
import { getDownload } from '#lib/api/downloads.js';
import { listQualityProfiles } from '#lib/api/quality.js';
import type { DownloadDetail } from '#lib/api/types.js';
import { findWant, getWantDetail, listMatches } from '#lib/api/wanted.js';
import { maybe, must } from '#lib/api/load.js';

export const load = async ({ params }) => {
	const found = await must(findWant(params.id));
	if (!found) error(404, 'Kobbler no longer wants this, or it never did.');
	const [detail, page, profiles] = await Promise.all([
		maybe(getWantDetail(found)),
		must(listMatches({ watch_pattern_id: found.id, limit: 50 })),
		maybe(listQualityProfiles())
	]);
	const ids = [...new Set(page.items.flatMap((m) => (m.download_id ? [m.download_id] : [])))].slice(
		0,
		12
	);
	const downloads = (
		await Promise.all(ids.map((id) => maybe(getDownload(id)).catch(() => undefined)))
	).filter((d): d is DownloadDetail => !!d);
	return {
		want: detail?.pattern ?? found,
		matches: page.items,
		next: page.next_cursor,
		profiles: profiles ?? [],
		downloads
	};
};
