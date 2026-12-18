import { describe, expect, it } from 'vitest';
import {
	accounts,
	activitySentence,
	engineOf,
	jobLine,
	runningLine,
	sinceStart,
	streamLine,
	usageLine,
	type EngineJob
} from './engine.js';

const rate = (b: number) => `${b} B/s`;
const job = (o: Partial<EngineJob>): EngineJob => ({
	id: 'j',
	phase: 'downloading',
	downloaded_bytes: 74,
	total_bytes: 100,
	speed_bps: 71,
	eta_seconds: 1,
	waiting: null,
	...o
});

it('engineOf', () => {
	expect(engineOf({ engine: 'not_configured' })).toBeNull();
	expect(
		engineOf({ engine: 'available', status: { activity: { kind: 'idle' }, speed_bps: 0 } })
	).not.toBeNull();
});

it.each([
	[{ kind: 'idle' as const }, 'Idle, waiting for something to do.'],
	[{ kind: 'paused_low_disk' as const }, 'Paused: the disk is nearly full.'],
	[{ kind: 'provider_failing' as const, host: 'news.x' }, "news.x isn't answering."]
])('activitySentence %#', (a, want) => expect(activitySentence(a)).toBe(want));

it.each([
	[
		{
			jobs: [job({})],
			streams: [
				{
					id: 1,
					name: 'x',
					kind: 'playing' as const,
					position_percent: 3,
					speed_bps: 1,
					release_key: 'r',
					output: 0,
					sent_bytes: 0
				}
			]
		},
		'1 download, 1 stream'
	],
	[{ jobs: [job({}), job({ phase: 'queued' })], streams: [] }, '1 download, 1 waiting'],
	[{ jobs: [], streams: [] }, 'nothing running']
])('runningLine %#', (e, want) => expect(runningLine(e)).toBe(want));

describe('accounts', () => {
	const servers = [
		{ id: '2', name: 'Tweaknews', host: 'tn', priority: 1, backbone: 'BaseIP', enabled: true },
		{
			id: '1',
			name: 'Newsgroup Ninja',
			host: 'ngn',
			priority: 0,
			backbone: 'Omicron',
			enabled: true
		}
	];
	const providers = [
		{ host: 'tn', in_use: 39, open: 39, max: 39, failing: false },
		{ host: 'odd', in_use: 0, open: 0, max: 10, failing: true },
		{ host: 'ngn', in_use: 49, open: 49, max: 49, failing: false }
	];
	it('names, orders and shares', () => {
		const jobs = [
			job({
				providers: [
					{ server_id: '1', host: 'ngn', bytes: 82 },
					{ server_id: '2', host: 'tn', bytes: 18 }
				]
			})
		];
		const out = accounts({ providers, jobs }, servers);
		expect(out.map((a) => a.name)).toEqual(['Newsgroup Ninja', 'Tweaknews', 'odd']);
		expect(out[0]).toMatchObject({ sub: 'Omicron · main', busy: 49, max: 49, share: 0.82 });
		expect(out[1].sub).toBe('BaseIP · backup');
		expect(out[2]).toMatchObject({ sub: 'odd', failing: true, share: 0 });
	});
	it('no share without job data', () =>
		expect(accounts({ providers, jobs: [] }, servers)[0].share).toBeUndefined());
});

it('job and stream lines', () => {
	expect(jobLine(job({}), rate)).toBe('Downloading · 74% · 71 B/s');
	expect(jobLine(job({ waiting: 'stream', speed_bps: null }), rate)).toBe(
		'Waiting while something streams · 74%'
	);
	expect(
		streamLine(
			{
				id: 1,
				name: 'x',
				kind: 'playing',
				position_percent: 40,
				speed_bps: 9,
				release_key: 'r',
				output: 0,
				sent_bytes: 0
			},
			rate
		)
	).toBe('Streaming · at 40% · 9 B/s');
});

describe('traffic', () => {
	const totals = (d: number, s: number, b = 0) => ({
		download_bytes: d,
		stream_bytes: s,
		background_bytes: b
	});
	const traffic = {
		accounts: [
			{
				server_id: 'a',
				host: 'news.a',
				today: totals(1024, 1024),
				last_30_days: totals(1024 ** 3, 0, 1024 ** 3)
			}
		]
	};
	it('usageLine sums what an account moved today and over 30 days', () => {
		expect(usageLine(traffic, 'news.a')).toBe('2 KB today · 2 GB in 30 days');
		expect(usageLine(traffic, 'news.b')).toBe('');
	});
	it('sinceStart names downloads, streams and when the engine started', () =>
		expect(
			sinceStart({ ...totals(5 * 1024 ** 3, 1024 ** 3, 1024), started_at: '2026-12-17T08:05:00Z' })
		).toEqual([
			{ value: '5', unit: 'GB', label: 'downloaded since it started' },
			{ value: '1', unit: 'GB', label: 'streamed since it started' }
		]));
});
