import type { SettingsSectionId, SettingsSummary } from '#lib/api/types.js';

export type HubRow = SettingsSummary['sections'][number]['rows'][number];
export type HubSection = { id: SettingsSectionId; rows: HubRow[] };

/** "18 of 19 on" under Where we look. */
export function onCount(rows: HubRow[]): string {
	const counted = rows.filter((r) => r.pill);
	if (!counted.length) return '';
	const on = counted.filter((r) => r.pill?.label !== 'Off').length;
	return `${on} of ${counted.length} on.`;
}
