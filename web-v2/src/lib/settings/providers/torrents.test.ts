import { describe, expect, it } from 'vitest';
import type { TorrentSettings, Vpn } from '#lib/api/torrents.js';
import { torrentDraft, torrentPayload, vpnPill } from './torrents.js';

const settings: TorrentSettings = {
	stream_with: 'transmission_for_private',
	streaming_only: true,
	index_downloads: true,
	download_limit_bps: 12_500_000,
	upload_limit_bps: null,
	seed_ratio: 1.5,
	seed_minutes: 90,
	keep_days: 7,
	trackers: ['udp://a.example:1/announce', 'https://b.example/announce']
};

describe('torrent settings', () => {
	it('survive a trip through the form', () => {
		expect(torrentPayload(torrentDraft(settings))).toEqual(settings);
	});
	it('read an empty box as no limit, and zero seeding as zero', () => {
		const d = { ...torrentDraft(settings), down: '', up: '0', ratio: '', hours: '0' };
		expect(torrentPayload(d)).toMatchObject({
			download_limit_bps: null,
			upload_limit_bps: null,
			seed_ratio: null,
			seed_minutes: 0
		});
	});
});

describe('vpn pill', () => {
	const v: Vpn = {
		configured: true,
		endpoint: 'vpn.example:51820',
		listen_port: null,
		indexers: false,
		debrid: false,
		engine: 'available',
		status: { configured: true, connected: true }
	};
	it.each([
		[v, 'Connected'],
		[{ ...v, status: { configured: true, connected: false } }, 'Not connected'],
		[{ ...v, configured: false }, 'Not set up'],
		[{ ...v, engine: 'unavailable' as const }, "Engine isn't answering"],
		[{ ...v, engine: 'not_configured' as const }, 'Not installed']
	])('%#: %s', (vpn, label) => {
		expect(vpnPill(vpn).label).toBe(label);
	});
});
