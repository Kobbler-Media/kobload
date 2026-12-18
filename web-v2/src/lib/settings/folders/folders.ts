import { formatAge, type FolderListing, type Tone } from '@koblibs/ui';
import type { BrowseResult, FolderKind, WatchFolder } from '#lib/api/watch-folders.js';

export const FOLDER_KINDS: { value: FolderKind; label: string }[] = [
	{ value: 'movie', label: 'Movies' },
	{ value: 'tv', label: 'TV' },
	{ value: 'book', label: 'Books' }
];

export function folderPill(f: WatchFolder): { label: string; tone: Tone } {
	if (!f.enabled) return { label: 'Off', tone: 'quiet' };
	if (f.scan_status === 'error') return { label: 'Problem', tone: 'bad' };
	if (f.scan_status === 'scanning') return { label: 'Checking', tone: 'busy' };
	return { label: 'Watching', tone: 'ok' };
}

export function folderSub(f: WatchFolder): string {
	const kind = FOLDER_KINDS.find((k) => k.value === f.media_type)?.label ?? f.media_type;
	const checked = f.last_scan_at ? `checked ${formatAge(f.last_scan_at)}` : 'not checked yet';
	return [kind, f.path, checked, f.recursive ? 'with subfolders' : ''].filter(Boolean).join(' · ');
}

export function folderProblem(f: WatchFolder): string {
	if (f.scan_status !== 'error') return '';
	const retry = f.next_retry_at
		? ` Tries again ${new Date(f.next_retry_at).toLocaleString()}.`
		: '';
	return `${f.scan_error ?? 'The last check failed.'}${retry}`;
}

export const toListing = (r: BrowseResult): FolderListing => ({
	path: r.current_path,
	parent: r.parent_path,
	folders: r.directories
});
