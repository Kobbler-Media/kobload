import { formatBytes } from '@koblibs/ui';
import type {
	DownloadListItem,
	DownloadStreamEvent,
	DownloadView,
	Kind,
	Pill
} from '#lib/api/types.js';

// The API's active set (submitting, queued, downloading, pending_retry) plus older and transitional names.
const ACTIVE = new Set([
	'submitting',
	'pending',
	'queued',
	'downloading',
	'pending_retry',
	'processing',
	'paused'
]);
const VIEW_STATUSES: Record<DownloadView, Set<string>> = {
	now: ACTIVE,
	finished: new Set(['completed', 'imported', 'seeding', 'cancelled']),
	problems: new Set(['failed'])
};

export const isActive = (d: Pick<DownloadListItem, 'status'>) => ACTIVE.has(d.status);
/** queued and downloading are what the download app still holds; v1 cancelled only those for torrents. */
export const inClient = (d: Pick<DownloadListItem, 'status'>) =>
	d.status === 'queued' || d.status === 'downloading';

/** The API sends the contract's fields once its history work is deployed; older ones don't. */
export const isEnriched = (d: DownloadListItem) => d.pill !== undefined;

export function matchesView(d: DownloadListItem, view: DownloadView | ''): boolean {
	if (!view) return true;
	if (view === 'problems' && (d.pill?.tone === 'err' || d.callback_error)) return true;
	return VIEW_STATUSES[view].has(d.status);
}

/** Filters an older API ignores (view=, kind=) are applied here as well; on a new API it's a no-op. */
export function keep(d: DownloadListItem, view: DownloadView | '', kind: Kind | ''): boolean {
	if (!isEnriched(d) && !matchesView(d, view)) return false;
	return !kind || !d.kind || d.kind === kind;
}

const pct = (p: number | null) => (p === null ? '' : ` ${Math.round(p * 100)}%`);

const STATUS_PILLS: Record<string, Pill> = {
	pending: { label: 'Next in line', tone: 'neutral' },
	submitting: { label: 'Next in line', tone: 'neutral' },
	pending_retry: { label: 'Trying again soon', tone: 'warn' },
	queued: { label: 'Next in line', tone: 'neutral' },
	paused: { label: 'Paused', tone: 'warn' },
	processing: { label: 'Checking files', tone: 'live' },
	seeding: { label: 'Sharing', tone: 'ok' },
	completed: { label: 'Downloaded', tone: 'ok' },
	imported: { label: 'In Kobbler', tone: 'ok' },
	failed: { label: 'Failed', tone: 'err' },
	cancelled: { label: 'Cancelled', tone: 'neutral' }
};

/** The row's one pill: the server's when it sends one, else read from the status. */
export function rowPill(d: DownloadListItem): Pill {
	if (d.pill) return d.pill;
	if (d.status === 'downloading') return { label: `Downloading${pct(d.progress)}`, tone: 'live' };
	if (d.status === 'completed' && d.import_confirmed_at) return STATUS_PILLS.imported;
	if (d.status === 'completed' && d.callback_error && !d.callback_sent_at)
		return { label: "Kobbler didn't answer", tone: 'warn' };
	return STATUS_PILLS[d.status] ?? { label: d.status.replace(/[_-]+/g, ' '), tone: 'neutral' };
}

export const rowTitle = (d: DownloadListItem) => d.title ?? d.name;

export function rowSize(d: DownloadListItem): number | undefined {
	const files = d.files_json?.reduce((n, f) => n + (f.size ?? 0), 0);
	if (files) return files;
	if (d.client_progress?.total_size) return d.client_progress.total_size;
	const s = d.release_payload?.size;
	return typeof s === 'number' && s > 0 ? s : undefined;
}

export function rowMeta(d: DownloadListItem): string {
	if (d.meta) return d.meta;
	const size = rowSize(d);
	return [
		d.protocol === 'usenet' ? 'Usenet' : d.protocol === 'torrent' ? 'Torrent' : d.protocol,
		size ? formatBytes(size) : '',
		d.download_client_name ?? ''
	]
		.filter(Boolean)
		.join(' · ');
}

/** "1m 26s", "33s", "2h 4m". */
export function duration(ms: number): string {
	const s = Math.max(0, Math.round(ms / 1000));
	if (s < 60) return `${s}s`;
	const m = Math.floor(s / 60);
	if (m < 60) return `${m}m ${s % 60}s`;
	return `${Math.floor(m / 60)}h ${m % 60}m`;
}

const dayStart = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();

/** "Today", "Yesterday", "14 Dec" (and the year once it isn't this one). */
export function dayLabel(iso: string, now: Date): string {
	const d = new Date(iso);
	const days = Math.round((dayStart(now) - dayStart(d)) / 86_400_000);
	if (days === 0) return 'Today';
	if (days === 1) return 'Yesterday';
	return d.toLocaleDateString('en-GB', {
		day: 'numeric',
		month: 'short',
		year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric'
	});
}

/** Local calendar day (YYYY-MM-DD) a download belongs to on the list. */
export function dayOf(d: Pick<DownloadListItem, 'finished_at' | 'created_at'>): string {
	const t = new Date(d.finished_at ?? d.created_at);
	const p = (n: number) => String(n).padStart(2, '0');
	return `${t.getFullYear()}-${p(t.getMonth() + 1)}-${p(t.getDate())}`;
}

export type DayGroup = { label: string; items: DownloadListItem[] };

/** Active downloads first under "Now", then one group per day, newest first, in arrival order. */
export function dayGroups(items: DownloadListItem[], now: Date): DayGroup[] {
	const groups: DayGroup[] = [];
	const live = items.filter(isActive);
	if (live.length) groups.push({ label: 'Now', items: live });
	for (const d of items) {
		if (isActive(d)) continue;
		const label = dayLabel(d.finished_at ?? d.created_at, now);
		const last = groups.at(-1);
		if (last && last.label === label) last.items.push(d);
		else groups.push({ label, items: [d] });
	}
	return groups;
}

/** Applies one /downloads/stream event to the loaded list. New rows go on top only when they pass the filter. */
export function applyEvent(
	items: DownloadListItem[],
	ev: DownloadStreamEvent,
	pass: (d: DownloadListItem) => boolean
): DownloadListItem[] {
	if (ev.type === 'snapshot') {
		const fresh = new Map(ev.downloads.map((d) => [d.id, d]));
		return items.map((d) => fresh.get(d.id) ?? d);
	}
	const d = ev.download;
	const at = items.findIndex((i) => i.id === d.id);
	if (at >= 0) return items.map((i, n) => (n === at ? { ...i, ...d } : i));
	return ev.type === 'created' && pass(d) ? [d, ...items] : items;
}

export const isStreamEvent = (x: unknown): x is DownloadStreamEvent =>
	typeof x === 'object' &&
	x !== null &&
	['snapshot', 'created', 'updated'].includes((x as { type?: string }).type ?? '');
