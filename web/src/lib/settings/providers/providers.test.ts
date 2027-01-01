import { describe, expect, it } from 'vitest';
import type { ClientType, DownloadClient } from '#lib/api/clients.js';
import type { DebridProvider } from '#lib/api/debrid.js';
import type { IndexerHandler, IndexerSource } from '#lib/api/indexers.js';
import type { CatalogEntry } from '#lib/api/types.js';
import type { UsenetServer } from '#lib/api/usenet.js';
import { catalogTiles, filledIn, shortlist, testTicks } from './checks.js';
import { clientDraft, clientPayload, clientProblem, clientTestBody, switchType } from './client.js';
import {
	debridDraft,
	debridPayload,
	debridPill,
	debridProblem,
	debridTicks,
	lastFour
} from './debrid.js';
import {
	authNotice,
	handlerConfig,
	appsFor,
	indexerDraft,
	isPrivateSite,
	indexerPayload,
	indexerPill,
	indexerProblem,
	migrationLabel,
	needValue,
	prowlarrFeeds,
	setNeed,
	visibleIndexers,
	withApp,
	withDefaults
} from './indexer.js';
import {
	connectionsText,
	endpointChanged,
	expiry,
	failingHost,
	networkNote,
	usenetDraft,
	usenetPayload,
	usenetPill,
	usenetProblem,
	usenetUsage,
	withTls
} from './usenet.js';

const server = (o: Partial<UsenetServer> = {}): UsenetServer => ({
	id: 's1',
	name: 'Ninja',
	host: 'news.newsgroup.ninja',
	port: 563,
	tls: true,
	verify_cert: true,
	ip_preference: 'any',
	connections: 49,
	priority: 0,
	backbone: 'Omicron',
	retention_days: null,
	expires_on: null,
	quota_bytes: null,
	username: 'kob',
	has_password: true,
	account_connection_cap: 50,
	effective_connections: null,
	enabled: true,
	created_at: '',
	updated_at: '',
	...o
});

const source = (o: Partial<IndexerSource> = {}): IndexerSource => ({
	id: 'i1',
	name: 'NZBgeek',
	handler_type: 'newznab',
	handler_config: { base_url: 'https://api.nzbgeek.info', api_key: 'k' },
	category_ids: [5000, 5030],
	media_type_ids: [],
	enabled: true,
	last_check_at: null,
	last_error: null,
	priority: 90,
	last_success_at: null,
	last_failure_at: null,
	consecutive_failures: 0,
	health_status: 'healthy',
	auth_failed_at: null,
	seed_ratio: null,
	seed_time_minutes: null,
	capabilities: null,
	caps_fetched_at: null,
	api_limit_daily: 2500,
	api_calls_today: 111,
	search_mode: 'full',
	auto_throttle: true,
	debrid_mode: 'never',
	tracker_access: null,
	download_client_id: null,
	skip_vpn: false,
	created_at: '',
	...o
});

const NOW = new Date('2026-12-18T12:00:00');

describe('usenet', () => {
	it('seeds a new account from the catalogue', () => {
		const d = usenetDraft(
			null,
			{ host: 'news.eweka.nl', port: 563, tls: true, connections: 50, retention_days: 6695 },
			'Eweka',
			'Omicron'
		);
		expect(d).toMatchObject({
			name: 'Eweka',
			host: 'news.eweka.nl',
			port: 563,
			connections: 50,
			backbone: 'Omicron',
			retention_days: 6695
		});
	});

	it.each<[boolean, number, number]>([
		[false, 563, 119],
		[true, 119, 563],
		[false, 8563, 8563]
	])('TLS %s moves port %s to %s', (tls, from, to) => {
		expect(withTls({ ...usenetDraft(server()), tls: !tls, port: from }, tls).port).toBe(to);
	});

	it('round-trips a saved server into the same payload, quota as GB', () => {
		const p = usenetPayload(
			usenetDraft(server({ quota_bytes: 5_000_000_000, expires_on: '2027-01-01' }))
		);
		expect(p).toMatchObject({
			host: 'news.newsgroup.ninja',
			quota_bytes: 5_000_000_000,
			expires_on: '2027-01-01',
			password: null,
			backbone: 'Omicron'
		});
	});

	it.each<[string, Partial<ReturnType<typeof usenetDraft>>, string]>([
		['needs a name', { name: ' ' }, 'Give it a name.'],
		['needs a host', { host: '' }, 'Type the server address.'],
		[
			'rejects line breaks',
			{ password: 'a\nb' },
			"The username and password can't contain line breaks."
		],
		['checks the port', { port: 70000 }, 'The port is a number from 1 to 65535.'],
		['needs a connection', { connections: 0 }, 'Use at least 1 connection.'],
		[
			'asks for the password again after the host moves',
			{ host: 'news.other.com' },
			'Type the password again: the server, port or encryption changed.'
		],
		['is fine as saved', {}, '']
	])('%s', (_, change, want) => {
		const s = server();
		expect(usenetProblem({ ...usenetDraft(s), ...change }, s)).toBe(want);
	});

	it('only treats host, port and TLS as a new endpoint', () => {
		const s = server();
		expect(endpointChanged({ ...usenetDraft(s), name: 'x', connections: 3 }, s)).toBe(false);
		expect(endpointChanged({ ...usenetDraft(s), host: 'NEWS.newsgroup.ninja ' }, s)).toBe(false);
		expect(endpointChanged({ ...usenetDraft(s), tls: false }, s)).toBe(true);
	});

	it.each<[string | null, ReturnType<typeof expiry>]>([
		[null, null],
		['2026-12-17', 'expired'],
		['2026-12-30', 'soon'],
		['2027-03-01', null]
	])('expiry(%s) = %s', (on, want) => expect(expiry(on, NOW)).toBe(want));

	it.each<[string, Partial<UsenetServer>, string | null, string]>([
		['off', { enabled: false }, null, 'Off'],
		['expired', { expires_on: '2026-01-01' }, null, 'Expired'],
		['failing host', {}, 'NEWS.newsgroup.ninja', 'Failing'],
		['SAB holds every connection', { effective_connections: 0 }, null, 'Not in use'],
		['working', {}, null, 'Working']
	])('pill when %s', (_, o, failing, label) =>
		expect(usenetPill(server(o), failing, NOW).label).toBe(label)
	);

	it.each<[Partial<UsenetServer>, string]>([
		[{ effective_connections: 0 }, '0 of 49 connections, SABnzbd uses the whole allowance'],
		[{ effective_connections: 30 }, '30 of 49 connections, SABnzbd holds the rest'],
		[{}, '49 connections']
	])('connections %o', (o, want) => expect(connectionsText(server(o))).toBe(want));

	it('makes a second account on the same network a backup', () => {
		const n = networkNote({ backbone: 'omicron' }, [server()]);
		expect(n?.backupTier).toBe(1);
		expect(n?.note).toContain('Ninja');
		expect(networkNote({ backbone: 'Omicron' }, [server()], 's1')).toBeNull();
		expect(networkNote({ backbone: '' }, [server()])).toBeNull();
	});

	it('reads the failing host from the engine status', () => {
		expect(
			failingHost({
				engine: 'available',
				status: { activity: { kind: 'provider_failing', host: 'h' }, speed_bps: null }
			})
		).toBe('h');
		expect(
			failingHost({ engine: 'available', status: { activity: { kind: 'idle' }, speed_bps: null } })
		).toBeNull();
		expect(failingHost({ engine: 'not_configured' })).toBeNull();
	});
});

describe('usenet usage', () => {
	const totals = (d: number, s = 0, b = 0) => ({
		download_bytes: d,
		stream_bytes: s,
		background_bytes: b
	});
	const accounts = [
		{
			server_id: 's1',
			today: totals(1024, 1024),
			last_30_days: totals(1024 ** 3),
			quota_used_bytes: 4 * 1024 ** 3
		}
	];
	it('says what the account moved today and in 30 days', () =>
		expect(usenetUsage(server(), accounts)).toEqual({ line: '2 KB today · 1 GB in 30 days' }));
	it("meters a block account against its allowance with the engine's own count", () =>
		expect(usenetUsage(server({ quota_bytes: 10 * 1024 ** 3 }), accounts)).toEqual({
			line: '2 KB today · 1 GB in 30 days',
			allowance: { used: 4 * 1024 ** 3, max: 10 * 1024 ** 3 }
		}));
	it("has no meter while the engine can't say what was used", () => {
		expect(usenetUsage(server({ id: 'other' }), accounts)).toBeNull();
		expect(usenetUsage(server({ id: 'other', quota_bytes: 10 }), accounts)).toBeNull();
		const unknown = [{ ...accounts[0], quota_used_bytes: undefined }];
		expect(usenetUsage(server({ quota_bytes: 10 }), unknown)).toEqual({
			line: '2 KB today · 1 GB in 30 days'
		});
	});
});

describe('indexers', () => {
	const handlers: IndexerHandler[] = [
		{ id: 'newznab', name: 'Newznab', config_schema: {} },
		{ id: 'cardigann', name: 'Cardigann', config_schema: {} },
		{
			id: 'mam',
			name: 'MyAnonaMouse',
			config_schema: {
				fields: [
					{ name: 'mam_id', label: 'MAM ID', type: 'password', required: true },
					{ name: 'vip', label: 'VIP only', type: 'checkbox', default: false }
				]
			}
		}
	];
	const defs = [
		{
			name: 'tl',
			description: '',
			site_type: 'private',
			language: 'en',
			links: [],
			settings: [
				{
					name: 'info',
					setting_type: 'info',
					label: 'Note',
					default: 'Read me',
					options: null,
					info_description: null
				},
				{
					name: 'cookie',
					setting_type: 'text',
					label: 'Cookie',
					default: null,
					options: null,
					info_description: null
				},
				{
					name: 'sort',
					setting_type: 'select',
					label: 'Sort',
					default: 'time',
					options: { time: 'Time' },
					info_description: null
				}
			]
		}
	];

	it.each<[string, IndexerSource, Record<string, unknown>]>([
		[
			'newznab',
			source(),
			{ base_url: 'https://api.nzbgeek.info', api_key: 'k', poll_interval_minutes: 15 }
		],
		[
			'prowlarr',
			source({ handler_type: 'prowlarr', handler_config: { base_url: 'http://p', api_key: 'x' } }),
			{ base_url: 'http://p', api_key: 'x' }
		],
		[
			'private torznab',
			source({
				handler_type: 'torznab',
				handler_config: { base_url: 'http://t', api_key: 'x', access: 'private' }
			}),
			{ base_url: 'http://t', api_key: 'x', access: 'private', poll_interval_minutes: 15 }
		],
		[
			'automatic torznab',
			source({ handler_type: 'torznab', handler_config: { base_url: 'http://t', api_key: 'x' } }),
			{ base_url: 'http://t', api_key: 'x', poll_interval_minutes: 15 }
		],
		[
			'cardigann',
			source({
				handler_type: 'cardigann',
				handler_config: { definition: 'tl', settings: { cookie: 'c' }, poll_interval_minutes: 30 }
			}),
			{ definition: 'tl', settings: { cookie: 'c' }, poll_interval_minutes: 30 }
		],
		[
			'schema handler',
			source({ handler_type: 'mam', handler_config: { mam_id: 'abc' } }),
			{ mam_id: 'abc' }
		]
	])('keeps a %s config through the draft', (_, src, want) => {
		expect(handlerConfig(indexerDraft(src), handlers)).toEqual(want);
	});

	it('sends every advanced field', () => {
		const p = indexerPayload(
			{
				...indexerDraft(source()),
				category_ids: ['5000', 'x', ' 5040'],
				seed_ratio: 1.5,
				search_mode: 'rss_only',
				debrid_mode: 'both',
				api_limit_daily: null
			},
			handlers
		);
		expect(p).toMatchObject({
			category_ids: [5000, 5040],
			seed_ratio: 1.5,
			search_mode: 'rss_only',
			debrid_mode: 'both',
			api_limit_daily: null,
			auto_throttle: true,
			priority: 90
		});
		expect(p.media_type_ids).toBeUndefined();
	});

	it.each([
		[null, null],
		[4320, 72],
		[90, 1.5]
	])('shows a seeding time of %s minutes as %s hours and saves it unchanged', (minutes, hours) => {
		const d = indexerDraft(source({ seed_time_minutes: minutes }));
		expect(d.seed_hours).toBe(hours);
		expect(indexerPayload(d, handlers).seed_time_minutes).toBe(minutes);
	});

	it('keeps, changes and clears the download app', () => {
		const d = indexerDraft(source({ download_client_id: 'c1' }));
		expect(indexerPayload(d, handlers).download_client_id).toBe('c1');
		expect(
			indexerPayload({ ...d, download_client_id: '' }, handlers).download_client_id
		).toBeNull();
	});

	it('keeps skipping the VPN until another app is picked', () => {
		const d = indexerDraft(source({ download_client_id: 'c1', skip_vpn: true }));
		expect(indexerPayload(d, handlers).skip_vpn).toBe(true);
		expect(indexerPayload(withApp(d, 'c2'), handlers)).toMatchObject({
			download_client_id: 'c2',
			skip_vpn: false
		});
		expect(indexerDraft().skip_vpn).toBe(false);
	});

	it.each([
		['torrentday', '', ['', 'engine', 'transmission']],
		['torrentday', 'off', ['', 'engine', 'transmission', 'off']],
		['newznab', '', []],
		['newznab', 'usenet', ['', 'usenet']],
		['prowlarr', '', []]
	])('offers %s the apps that fit, with %s picked', (handler_type, picked, want) => {
		const app = (id: string, protocol = 'torrent', enabled = true) =>
			({ id, name: id, protocol, enabled }) as DownloadClient;
		const apps = [
			app('engine'),
			app('transmission'),
			app('off', 'torrent', false),
			app('usenet', 'usenet')
		];
		const offered = appsFor({ handler_type, download_client_id: picked }, apps);
		expect(offered.map((o) => o.value)).toEqual(want);
	});

	it.each([
		['torrentday', '', null, null, true],
		['mam', '', null, null, true],
		['cardigann', '', 'semi-private', null, true],
		['cardigann', '', 'public', null, false],
		['torznab', '', null, 'private', true],
		['torznab', 'public', null, 'private', false],
		['newznab', '', null, null, false]
	] as const)('tells whether a %s site is private', (handler_type, access, type, said, want) => {
		expect(isPrivateSite({ handler_type, access }, type, said)).toBe(want);
	});

	it('fills a definition and a schema with their defaults, keeping typed values', () => {
		const card = withDefaults(
			{
				...indexerDraft(null, { handler_type: 'cardigann', definition: 'tl' }),
				settings: { cookie: 'mine' }
			},
			defs,
			handlers
		);
		expect(card.settings).toEqual({ cookie: 'mine', sort: 'time' });
		expect(card.name).toBe('tl');
		const mam = withDefaults(indexerDraft(null, { handler_type: 'mam' }), defs, handlers);
		expect(mam.dynamic).toEqual({ vip: 'false' });
	});

	it('puts catalogue needs where the handler reads them', () => {
		const card = setNeed(
			indexerDraft(null, { handler_type: 'cardigann', definition: 'tl' }),
			'cookie',
			'c'
		);
		expect(card.settings.cookie).toBe('c');
		expect(needValue(card, 'cookie')).toBe('c');
		const nz = setNeed(indexerDraft(null, { handler_type: 'newznab' }), 'api_key', 'k');
		expect(nz.api_key).toBe('k');
		expect(
			needValue(setNeed(indexerDraft(null, { handler_type: 'mam' }), 'mam_id', 'm'), 'mam_id')
		).toBe('m');
	});

	it.each<[string, Partial<ReturnType<typeof indexerDraft>>, string]>([
		['a name', { name: '' }, 'Give it a name.'],
		['an address', { base_url: '' }, 'Type the address.'],
		['a schema field', { handler_type: 'mam', dynamic: {} }, 'Fill in MAM ID.'],
		['nothing', {}, '']
	])('asks for %s', (_, o, want) =>
		expect(indexerProblem({ ...indexerDraft(source()), ...o }, handlers)).toBe(want)
	);

	it.each<[string, Partial<IndexerSource>, string]>([
		[
			'sign-in expired',
			{ auth_failed_at: '2026-12-01T00:00:00Z', health_status: 'auth_failed' },
			'Sign-in expired'
		],
		['off', { enabled: false }, 'Off'],
		['failing', { health_status: 'unhealthy' }, 'Failing'],
		['in trouble', { health_status: 'degraded' }, 'Having trouble'],
		['resting', { rate_limited_until: '2099-01-01T00:00:00Z' }, 'Resting'],
		['working', {}, 'Working']
	])('pill when %s', (_, o, label) => expect(indexerPill(source(o)).label).toBe(label));

	it.each<[string, string]>([
		['mam', 'MAM ID cookie'],
		['torrentday', 'cookie'],
		['newznab', 'API key']
	])('names the %s credential to replace', (h, want) => {
		expect(
			authNotice(source({ handler_type: h, auth_failed_at: '2026-12-01T00:00:00Z' }))
		).toContain(want);
		expect(authNotice(source({ handler_type: h }))).toBeNull();
	});

	it('hides Prowlarr feeds and counts them under Prowlarr', () => {
		const p = source({
			id: 'p',
			handler_type: 'prowlarr',
			handler_config: { base_url: 'http://p' }
		});
		const feeds = [1, 2].map((n) =>
			source({
				id: `f${n}`,
				handler_type: 'prowlarr_rss',
				handler_config: { base_url: 'http://p' }
			})
		);
		const all = [p, ...feeds, source()];
		expect(visibleIndexers(all).map((x) => x.id)).toEqual(['p', 'i1']);
		expect(prowlarrFeeds(p, all)).toBe(2);
	});

	it.each<[Parameters<typeof migrationLabel>[0], string]>([
		[{ status: { type: 'will_create' }, existing_source_name: null }, 'New'],
		[{ status: { type: 'already_exists' }, existing_source_name: 'Geek' }, 'Already here as Geek'],
		[
			{ status: { type: 'unsupported', reason: 'no definition' }, existing_source_name: null },
			"Can't move: no definition"
		],
		[
			{ status: { type: 'missing_fields', fields: ['cookie'] }, existing_source_name: null },
			'Needs cookie'
		]
	])('migration status %o', (item, want) => expect(migrationLabel(item)).toBe(want));
});

describe('debrid', () => {
	const p = (o: Partial<DebridProvider> = {}): DebridProvider => ({
		id: 'd',
		name: 'Real-Debrid',
		provider_type: 'real_debrid',
		last4: 'b20e',
		enabled: true,
		priority: 0,
		created_at: '',
		updated_at: '',
		account: { premium: true, expires_at: '2027-06-01T00:00:00Z', checked_at: null },
		...o
	});
	const now = Date.parse('2026-12-18T00:00:00Z');

	it.each<[string, Partial<DebridProvider>, string]>([
		['off', { enabled: false }, 'Off'],
		['own engine', { provider_type: 'usenet', account: undefined }, 'Working'],
		[
			'sign-in error',
			{ account: { premium: null, expires_at: null, checked_at: null, error: 'bad token' } },
			"Can't sign in"
		],
		[
			'expired',
			{ account: { premium: true, expires_at: '2026-12-01T00:00:00Z', checked_at: null } },
			'Expired'
		],
		['free', { account: { premium: false, expires_at: null, checked_at: null } }, 'Not premium'],
		[
			'expiring',
			{ account: { premium: true, expires_at: '2026-12-25T00:00:00Z', checked_at: null } },
			'Expires soon'
		],
		['working', {}, 'Working']
	])('pill when %s', (_, o, label) => expect(debridPill(p(o), now).label).toBe(label));

	it('keeps the own-engine entry keyless and names new ones after the service', () => {
		expect(debridDraft(null, 'torbox').name).toBe('TorBox');
		expect(debridPayload({ ...debridDraft(null, 'usenet'), api_key: 'stray' }).api_key).toBe('');
		expect(debridProblem(debridDraft(null, 'usenet'))).toBe('');
		expect(debridProblem(debridDraft(null, 'real_debrid'))).toBe('Paste the API token.');
	});

	it('shows only the last four of a key', () => {
		expect(lastFour('b20e')).toBe('ending b20e');
		expect(lastFour(null)).toBe('');
		expect(debridDraft(p()).api_key).toBe('');
	});

	it('turns account details into ticks', () => {
		const t = debridTicks({
			success: true,
			message: 'ok',
			account: {
				username: 'me',
				premium: true,
				expiration: '2027-06-01',
				remaining_traffic: '2 TB'
			}
		});
		expect(t.map((x) => x.title)).toEqual([
			'Signed in',
			'Account me',
			'Premium account',
			'2 TB left'
		]);
		expect(debridTicks({ success: false, message: 'nope' })[0]).toMatchObject({
			state: 'err',
			body: 'nope'
		});
	});
});

describe('download apps', () => {
	const types: ClientType[] = [
		{
			id: 'transmission',
			name: 'Transmission',
			protocol: 'torrent',
			fields: [
				{ name: 'base_url', label: 'Base URL', field_type: 'text', required: true },
				{ name: 'password', label: 'Password', field_type: 'password' }
			]
		},
		{
			id: 'sabnzbd',
			name: 'SABnzbd',
			protocol: 'usenet',
			fields: [
				{ name: 'base_url', label: 'Base URL', field_type: 'text', required: true },
				{ name: 'api_key', label: 'API key', field_type: 'text', required: true }
			]
		}
	];
	const existing = [{ protocol: 'torrent', is_default: true } as DownloadClient];

	it('names a new app after its type, defaults only where nothing is, deletes usenet after import', () => {
		const t = clientDraft(null, 'transmission', types, existing);
		expect(t).toMatchObject({
			name: 'Transmission',
			is_default: false,
			delete_after_import: false
		});
		const s = switchType(t, 'sabnzbd', types, existing);
		expect(s).toMatchObject({ name: 'SABnzbd', is_default: true, delete_after_import: true });
		expect(switchType({ ...t, name: 'Mine' }, 'sabnzbd', types, existing).name).toBe('Mine');
	});

	it('asks for required fields and sends only the type fields to test', () => {
		const d = {
			...clientDraft(null, 'sabnzbd', types, []),
			fields: { base_url: 'http://sab', api_key: '', category: 'x' }
		};
		expect(clientProblem(d, types[1])).toBe('Fill in API key.');
		expect(clientTestBody(d, types[1])).toEqual({ client_type: 'sabnzbd', base_url: 'http://sab' });
	});

	it('turns empty fields into nulls and numbers into numbers', () => {
		const d = {
			...clientDraft(null, 'transmission', types, []),
			fields: { base_url: ' http://t ', seed_ratio: '1.5', seed_time_minutes: '90', password: '' }
		};
		expect(clientPayload(d, types[0])).toMatchObject({
			base_url: 'http://t',
			seed_ratio: 1.5,
			seed_time_minutes: 90,
			password: null,
			protocol: 'torrent'
		});
	});
});

describe('catalogue', () => {
	const e = (o: Partial<CatalogEntry>): CatalogEntry => ({
		id: 'x',
		name: 'X',
		kind: 'usenet',
		blurb: '',
		prefill: {},
		needs: [],
		...o
	});

	it('labels tiles by network, then access', () => {
		expect(
			catalogTiles([
				e({ network: 'Omicron' }),
				e({ id: 'y', kind: 'torrent_site', access: 'semi-private' }),
				e({ id: 'z', kind: 'indexer' })
			]).map((t) => t.sub)
		).toEqual(['Omicron network', 'Semi private', 'Usenet index']);
	});

	it('shortlists long lists until a search narrows them', () => {
		const many = Array.from({ length: 30 }, (_, i) => e({ id: `s${i}`, name: `Site ${i}` }));
		expect(shortlist(many, '').more).toBe(19);
		expect(shortlist(many, 'site 2').shown.map((x) => x.id)).toEqual([
			's2',
			's20',
			's21',
			's22',
			's23',
			's24',
			's25',
			's26',
			's27',
			's28',
			's29'
		]);
	});

	it('writes what it filled in', () => {
		expect(
			filledIn(
				e({
					prefill: { host: 'news.eweka.nl', port: 563, tls: true },
					network: 'Omicron',
					limits: { connections: 50 }
				})
			)
		).toEqual([
			['Server', 'news.eweka.nl, port 563, encrypted'],
			['Network', 'Omicron'],
			['Connections', 'Up to 50 on the biggest plan. We lower it if the server turns one away.']
		]);
	});

	it('reads an old test as one tick', () => {
		expect(testTicks({ success: true, message: 'Connected' }, 'Signed in')).toEqual([
			{ state: 'ok', title: 'Signed in', body: 'Connected' }
		]);
	});
});
