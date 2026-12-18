import { describe, expect, it } from 'vitest';
import type { DownloadDetail } from '#lib/api/types.js';
import { eventSteps, idFacts, kobblerFacts, sampleLabels, stats } from './detail.js';

const d: DownloadDetail = {
	id: 'd1',
	name: 'Clayface.2026.1080p',
	protocol: 'usenet',
	status: 'completed',
	progress: 1,
	created_at: '2026-12-17T20:22:00Z',
	updated_at: '2026-12-17T20:25:00Z',
	error: null
};

describe('stats', () => {
	it('shows only what it knows', () => {
		expect(stats(d)).toEqual([]);
	});
	it('reads size from the story files, then speed and time', () => {
		const out = stats(
			{
				...d,
				duration_ms: 86_000,
				speed: { avg_bps: 78_000_000, peak_bps: 112_000_000, spark: [], samples: [] }
			},
			{ steps: [], files: [{ name: 'a.mkv', size: 1024 ** 3, kind: 'video' }], same_title: [] }
		);
		expect(out).toEqual([
			{ value: '1 GB', label: '1 file' },
			{ value: '1m 26s', label: 'to download' },
			{ value: '78', unit: 'MB/s', label: 'on average' },
			{ value: '112', unit: 'MB/s', label: 'at its fastest' }
		]);
	});
});

describe('sampleLabels', () => {
	it('needs two samples', () => expect(sampleLabels([[0, 1]])).toEqual([]));
	it('gives start, middle and end', () =>
		expect(
			sampleLabels([
				[0, 1],
				[1000, 1],
				[2000, 1]
			])
		).toHaveLength(3));
});

describe('eventSteps', () => {
	it('orders events and words them', () => {
		const steps = eventSteps([
			{
				id: '2',
				event_type: 'callback_failed',
				message: 'timeout',
				details: null,
				created_at: '2026-12-17T20:24:00Z'
			},
			{
				id: '1',
				event_type: 'status_changed',
				message: 'queued',
				details: null,
				created_at: '2026-12-17T20:22:00Z'
			}
		]);
		expect(steps.map((s) => [s.title, s.tone, s.body])).toEqual([
			['Status changed', 'neutral', 'queued'],
			['Callback failed', 'err', 'timeout']
		]);
	});
});

describe('facts', () => {
	it('lists only the callback facts that exist', () => {
		expect(
			kobblerFacts({ ...d, callback_url: 'http://k/cb', callback_error: 'refused' }).map(
				(r) => r[0]
			)
		).toEqual(['Address', 'Told Kobbler', 'Last error']);
	});
	it('lists the IDs for bug reports', () => {
		expect(
			idFacts({
				...d,
				external_id: 'SABnzbd_nzo_1',
				watch_pattern_source_system: 'kobbler',
				watch_pattern_source_id: '42'
			})
		).toEqual([
			['Download', 'd1'],
			['In the download app', 'SABnzbd_nzo_1'],
			['Want', 'kobbler/42']
		]);
	});
});
