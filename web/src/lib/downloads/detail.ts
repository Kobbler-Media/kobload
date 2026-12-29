import { formatBytes } from '@koblibs/ui';
import type { DownloadDetail, DownloadEvent, Story, StoryStep, Tone } from '#lib/api/types.js';
import { formatRate } from '#lib/shell/speed.js';
import { duration, rowSize } from './rows.js';

export const clock = (iso: string) =>
	new Date(iso).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });

const when = (iso: string) =>
	`${new Date(iso).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' })} at ${clock(iso)}`;

/** Under the title: what it is and when it was asked for. */
export function headerLine(d: DownloadDetail): string {
	return [
		d.meta,
		`asked for on ${when(d.created_at)}`,
		d.finished_at && d.duration_ms ? `done ${duration(d.duration_ms)} later` : ''
	]
		.filter(Boolean)
		.join(' · ');
}

export type Stat = { value: string; unit?: string; label: string };

function rateStat(bps: number, label: string): Stat {
	const [value, unit] = formatRate(bps).split(' ');
	return { value, unit, label };
}

/** The four numbers: size, time to download, average and fastest speed. Missing ones are left out. */
export function stats(d: DownloadDetail, story?: Story): Stat[] {
	const out: Stat[] = [];
	const files = story?.files ?? [];
	const size = files.reduce((n, f) => n + f.size, 0) || rowSize(d);
	if (size)
		out.push({
			value: formatBytes(size),
			label: files.length ? `${files.length} file${files.length === 1 ? '' : 's'}` : 'in size'
		});
	if (d.duration_ms) out.push({ value: duration(d.duration_ms), label: 'to download' });
	if (d.speed?.avg_bps) out.push(rateStat(d.speed.avg_bps, 'on average'));
	if (d.speed?.peak_bps) out.push(rateStat(d.speed.peak_bps, 'at its fastest'));
	return out;
}

/** Start, middle and end times under the speed chart. */
export function sampleLabels(samples: [number, number][]): string[] {
	if (samples.length < 2) return [];
	const t = (ms: number) => new Date(ms).toLocaleTimeString('en-GB');
	return [
		t(samples[0][0]),
		t(samples[Math.floor(samples.length / 2)][0]),
		t(samples[samples.length - 1][0])
	];
}

function eventTone(type: string): Tone {
	if (/fail|error|reject|removed|cancel/.test(type)) return 'err';
	if (/complete|import|success|sent/.test(type)) return 'ok';
	return 'neutral';
}

const humanize = (type: string) => {
	const s = type.replace(/[_-]+/g, ' ').trim();
	return s.charAt(0).toUpperCase() + s.slice(1);
};

/** Without the story endpoint, the logged events are the history: one plain step each. */
export function eventSteps(events: DownloadEvent[]): StoryStep[] {
	return [...events]
		.sort((a, b) => a.created_at.localeCompare(b.created_at))
		.map((e) => ({
			kind: 'retried',
			at: e.created_at,
			tone: eventTone(e.event_type),
			title: humanize(e.event_type),
			body: e.message ?? '',
			event_ids: [e.id]
		}));
}

/** What v1 called the download info and callback tracking, as label and value pairs. */
export function kobblerFacts(d: DownloadDetail): [string, string][] {
	const rows: [string, string | null | undefined][] = [
		['Address', d.callback_url],
		['Told Kobbler', d.callback_sent_at ? when(d.callback_sent_at) : 'Not yet'],
		['Kobbler confirmed it', d.import_confirmed_at ? when(d.import_confirmed_at) : undefined],
		['Attempts', d.callback_attempts ? String(d.callback_attempts) : undefined],
		['Last attempt', d.callback_last_attempt_at ? when(d.callback_last_attempt_at) : undefined],
		['Last error', d.callback_error]
	];
	return rows.filter((r): r is [string, string] => !!r[1]);
}

export function idFacts(d: DownloadDetail): [string, string][] {
	const rows: [string, string | null | undefined][] = [
		['Download', d.id],
		['In the download app', d.external_id],
		['Download app', d.download_client_name ?? d.download_client_id],
		['Requested by', d.api_key_name],
		[
			'Want',
			d.watch_pattern_source_system && d.watch_pattern_source_id
				? `${d.watch_pattern_source_system}/${d.watch_pattern_source_id}`
				: undefined
		],
		['File path', d.file_path],
		['Error', d.error],
		['Files scan error', d.files_scan_error]
	];
	return rows.filter((r): r is [string, string] => !!r[1]);
}
