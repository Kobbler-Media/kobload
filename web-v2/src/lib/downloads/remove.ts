import type { DownloadListItem } from '#lib/api/types.js';
import { isActive } from './rows.js';

export const protocolName = (p: string) =>
	p === 'usenet' ? 'the usenet app' : p === 'torrent' ? 'the torrent app' : `the ${p} app`;

/** Per protocol, how many of these downloads a download app still holds (what the cleanup boxes act on). */
export function cleanupCounts(
	items: DownloadListItem[],
	mode: 'remove' | 'clear'
): Record<string, number> {
	const out: Record<string, number> = {};
	for (const d of items) {
		if (mode === 'clear' && isActive(d)) continue;
		if (d.download_client_id === null) continue;
		out[d.protocol] = (out[d.protocol] ?? 0) + 1;
	}
	return Object.fromEntries(Object.entries(out).sort(([a], [b]) => a.localeCompare(b)));
}

export function removeTitle(items: DownloadListItem[], mode: 'remove' | 'clear'): string {
	if (mode === 'clear') return 'Clear finished downloads';
	if (items.length > 1) return `Remove ${items.length} downloads`;
	return items[0] && isActive(items[0]) ? 'Cancel this download' : 'Remove this download';
}
