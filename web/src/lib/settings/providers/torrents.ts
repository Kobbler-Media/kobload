import type { StreamWith, TorrentSettings, Vpn } from '#lib/api/torrents.js';
import type { Pill } from '#lib/api/types.js';

export const STREAM_WITH: { value: StreamWith; label: string; help: string }[] = [
	{
		value: 'transmission_for_private',
		label: 'Built-in engine, private on Transmission',
		help: 'Public torrents play through the VPN. Private ones play on Transmission, which their trackers know, and stay there to seed.'
	},
	{
		value: 'engine',
		label: 'Built-in engine only',
		help: 'Public torrents play through the VPN. Private torrents are not offered for streaming, unless their site is set to a download app.'
	},
	{
		value: 'transmission',
		label: 'Always Transmission',
		help: 'Everything plays on Transmission, on its own connection. Seeking is slower, and public torrents see your address unless Transmission has a VPN of its own.'
	}
];

const MB = 1_000_000;

export type TorrentDraft = {
	stream_with: StreamWith;
	streaming_only: boolean;
	index_downloads: boolean;
	down: string;
	up: string;
	ratio: string;
	hours: string;
	days: string;
	trackers: string;
};

const text = (n: number | null, per = 1) => (n === null ? '' : String(+(n / per).toFixed(2)));

export function torrentDraft(s: TorrentSettings): TorrentDraft {
	return {
		stream_with: s.stream_with,
		streaming_only: s.streaming_only,
		index_downloads: s.index_downloads,
		down: text(s.download_limit_bps, MB),
		up: text(s.upload_limit_bps, MB),
		ratio: text(s.seed_ratio),
		hours: text(s.seed_minutes, 60),
		days: String(s.keep_days),
		trackers: s.trackers.join('\n')
	};
}

const amount = (v: string | number, per = 1) => {
	const t = String(v ?? '').trim();
	return t === '' ? null : Math.round(Number(t) * per);
};

export function torrentPayload(d: TorrentDraft): TorrentSettings {
	const ratio = String(d.ratio ?? '').trim();
	return {
		stream_with: d.stream_with,
		streaming_only: d.streaming_only,
		index_downloads: d.index_downloads,
		download_limit_bps: amount(d.down, MB) || null,
		upload_limit_bps: amount(d.up, MB) || null,
		seed_ratio: ratio === '' ? null : Number(ratio),
		seed_minutes: amount(d.hours, 60),
		keep_days: amount(d.days) ?? 0,
		trackers: d.trackers
			.split(/\s+/)
			.map((t) => t.trim())
			.filter(Boolean)
	};
}

export function vpnPill(v: Vpn): Pill {
	if (v.engine === 'not_configured') return { label: 'Not installed', tone: 'neutral' };
	if (v.engine === 'unavailable') return { label: "Engine isn't answering", tone: 'err' };
	if (!v.configured) return { label: 'Not set up', tone: 'neutral' };
	return v.status?.connected
		? { label: 'Connected', tone: 'ok' }
		: { label: 'Not connected', tone: 'err' };
}

export function vpnSub(v: Vpn): string {
	if (v.engine === 'not_configured')
		return 'The torrent engine carries the VPN, and it is not running here';
	if (!v.configured) return 'Public torrents are not played until a VPN is added';
	if (v.status && !v.status.connected && v.status.reason) return v.status.reason;
	return v.endpoint ?? '';
}
