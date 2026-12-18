import { formatBytes } from '@koblibs/ui';
import type { TrafficTotals, UsenetActivity, UsenetStatus, UsenetTraffic } from '#lib/api/types.js';

export type EngineProvider = {
	host: string;
	in_use: number;
	open: number;
	max: number;
	failing: boolean;
};
export type EngineJob = {
	id: string;
	phase: 'queued' | 'paused' | 'downloading' | 'verifying' | 'repairing' | 'unpacking';
	downloaded_bytes: number;
	total_bytes: number;
	speed_bps: number | null;
	eta_seconds: number | null;
	waiting: 'stream' | 'low_disk' | null;
	providers?: { server_id: string; host: string; bytes: number }[];
};
export type EngineStream = {
	id: number;
	name: string;
	kind: 'playing' | 'caching_ahead' | 'preloading';
	position_percent: number | null;
	speed_bps: number | null;
	release_key: string;
	output: number;
	sent_bytes: number;
};
export type EngineStatus = {
	activity: UsenetActivity;
	speed_bps: number | null;
	providers: EngineProvider[];
	jobs: EngineJob[];
	streams: EngineStream[];
};

export type Server = {
	id: string;
	name: string;
	host: string;
	priority: number;
	backbone: string | null;
	enabled: boolean;
};

/** The engine's own status; the shell types only what the speed pill reads. */
export const engineOf = (s: UsenetStatus): EngineStatus | null =>
	s.engine === 'available' ? (s.status as unknown as EngineStatus) : null;

export function activitySentence(a: UsenetActivity): string {
	switch (a.kind) {
		case 'idle':
			return 'Idle, waiting for something to do.';
		case 'downloading':
			return 'Downloading.';
		case 'streaming':
			return 'Streaming.';
		case 'downloads_waiting_for_stream':
			return 'Downloads are waiting while something streams.';
		case 'paused_low_disk':
			return 'Paused: the disk is nearly full.';
		case 'provider_failing':
			return `${a.host} isn't answering.`;
	}
}

const plural = (n: number, one: string) => `${n} ${n === 1 ? one : one + 's'}`;

export function runningLine(e: Pick<EngineStatus, 'jobs' | 'streams'>): string {
	const parts: string[] = [];
	const active = e.jobs.filter((j) => j.phase !== 'queued' && j.phase !== 'paused').length;
	if (active) parts.push(plural(active, 'download'));
	if (e.streams.length) parts.push(plural(e.streams.length, 'stream'));
	const waiting = e.jobs.length - active;
	if (waiting) parts.push(`${waiting} waiting`);
	return parts.length ? parts.join(', ') : 'nothing running';
}

export type Account = {
	key: string;
	name: string;
	sub: string;
	busy: number;
	max: number;
	failing: boolean;
	share?: number;
};

/** Engine connection pools joined to the accounts set up in kobload, in the order they're used. */
export function accounts(
	e: Pick<EngineStatus, 'providers' | 'jobs'>,
	servers: Server[]
): Account[] {
	const bytes = new Map<string, number>();
	for (const j of e.jobs)
		for (const p of j.providers ?? []) bytes.set(p.host, (bytes.get(p.host) ?? 0) + p.bytes);
	const total = [...bytes.values()].reduce((n, b) => n + b, 0);
	const ordered = [...servers].sort((a, b) => a.priority - b.priority);
	const rank = (host: string) => {
		const i = ordered.findIndex((s) => s.host === host);
		return i < 0 ? ordered.length : i;
	};
	return [...e.providers]
		.sort((a, b) => rank(a.host) - rank(b.host))
		.map((p) => {
			const s = ordered.find((x) => x.host === p.host);
			const role = s ? (rank(p.host) === 0 ? 'main' : 'backup') : '';
			return {
				key: p.host,
				name: s?.name ?? p.host,
				sub: [s?.backbone, role].filter(Boolean).join(' · ') || p.host,
				busy: p.in_use,
				max: p.max,
				failing: p.failing,
				share: total ? (bytes.get(p.host) ?? 0) / total : undefined
			};
		});
}

const PHASE: Record<EngineJob['phase'], string> = {
	queued: 'Next in line',
	paused: 'Paused',
	downloading: 'Downloading',
	verifying: 'Checking the pieces',
	repairing: 'Repairing missing pieces',
	unpacking: 'Unpacking'
};

export function jobLine(j: EngineJob, rate: (bps: number) => string): string {
	const parts = [
		j.waiting === 'stream'
			? 'Waiting while something streams'
			: j.waiting === 'low_disk'
				? 'Waiting for disk space'
				: PHASE[j.phase]
	];
	if (j.total_bytes) parts.push(`${Math.floor((j.downloaded_bytes / j.total_bytes) * 100)}%`);
	if (j.speed_bps) parts.push(rate(j.speed_bps));
	return parts.join(' · ');
}

const STREAM_KIND: Record<EngineStream['kind'], string> = {
	playing: 'Streaming',
	caching_ahead: 'Reading ahead',
	preloading: 'Getting ready'
};

export function streamLine(s: EngineStream, rate: (bps: number) => string): string {
	const parts = [STREAM_KIND[s.kind]];
	if (s.position_percent !== null) parts.push(`at ${s.position_percent}%`);
	if (s.speed_bps) parts.push(rate(s.speed_bps));
	return parts.join(' · ');
}

export type TrafficAccount = UsenetTraffic['accounts'][number];

const trafficTotal = (t: TrafficTotals) => t.download_bytes + t.stream_bytes + t.background_bytes;

/** "2 KB today · 2 GB in 30 days". */
export const usageText = (a: Pick<TrafficAccount, 'today' | 'last_30_days'>) =>
	`${formatBytes(trafficTotal(a.today))} today · ${formatBytes(trafficTotal(a.last_30_days))} in 30 days`;

/** usageText for the account on this host; '' when it moved nothing on record. */
export function usageLine(traffic: Pick<UsenetTraffic, 'accounts'>, host: string): string {
	const a = traffic.accounts.find((x) => x.host === host);
	return a ? usageText(a) : '';
}

/** Tiles for what the engine moved since it last started. */
export function sinceStart(
	e: TrafficTotals & { started_at: string }
): { value: string; unit: string; label: string }[] {
	const tile = (bytes: number, label: string) => {
		const [value, unit] = formatBytes(bytes).split(' ');
		return { value, unit, label };
	};
	return [
		tile(e.download_bytes, 'downloaded since it started'),
		tile(e.stream_bytes, 'streamed since it started')
	];
}
