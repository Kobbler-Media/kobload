import type { SettingsHit } from '@koblibs/ui';
import { SETTINGS_SECTIONS, type SettingsSection } from './sections.js';

/** href: a page outside Settings (site definitions and logging live under Troubleshoot). */
export type HubHit = SettingsHit & { section: SettingsSection; anchor?: string; href?: string };

/** Everything findable from the Settings search box, in the words the screens use, with the
 *  old names as aliases so people who knew v1 still land in the right place. */
export const HUB_INDEX: (HubHit & { aliases?: string[] })[] = [
	{
		id: 'places',
		section: 'sources',
		label: 'Places to search',
		help: 'Usenet indexes and torrent sites',
		aliases: ['indexers', 'newznab', 'torznab', 'sites']
	},
	{
		id: 'add-site',
		section: 'sources',
		label: 'Add a site or index',
		help: 'From the provider list',
		aliases: ['catalogue', 'nzbgeek', 'add indexer']
	},
	{
		id: 'prowlarr',
		section: 'sources',
		anchor: 'prowlarr',
		label: 'Prowlarr',
		help: 'Sync, or move its sites to kobload',
		aliases: ['migrate', 'sync']
	},
	{
		id: 'cardigann',
		section: 'sources',
		label: 'Torrent site settings',
		help: "A site definition's own settings",
		aliases: ['cardigann', 'definition', 'cookie', 'mam', 'torrentday'],
		advanced: true
	},
	{
		id: 'search-mode',
		section: 'sources',
		label: 'Use it for: new releases or searching',
		help: 'Per site',
		aliases: ['search mode', 'rss only', 'backlog'],
		advanced: true
	},
	{
		id: 'debrid-mode',
		section: 'sources',
		label: 'Debrid streaming per site',
		aliases: ['debrid mode'],
		advanced: true
	},
	{
		id: 'api-limit',
		section: 'sources',
		label: 'Searches a day',
		help: 'Daily limit and slow down at 90%',
		aliases: ['api limit', 'auto throttle', 'apilimits'],
		advanced: true
	},
	{
		id: 'categories',
		section: 'sources',
		label: 'Categories a site searches',
		aliases: ['category ids'],
		advanced: true
	},
	{
		id: 'seeding',
		section: 'sources',
		label: 'Seed ratio and time per site',
		aliases: ['seed ratio', 'seed time'],
		advanced: true
	},
	{
		id: 'reset-health',
		section: 'sources',
		label: 'Reset health and retry',
		aliases: ['failures', 'health'],
		advanced: true
	},
	{
		id: 'streaming-sites',
		section: 'sources',
		anchor: 'streaming',
		label: 'Sites only used for streaming',
		aliases: ['public trackers']
	},
	{
		id: 'stream-sources',
		section: 'sources',
		anchor: 'stream-sources',
		label: 'Stream sources',
		help: 'Where kobload looks when you press play, and what waits for what',
		aliases: ['torrentio', 'zilean', 'eztv', 'stream order', 'fallback', 'public torrents']
	},
	{
		id: 'solver',
		section: 'sources',
		anchor: 'solver',
		label: 'Browser checks',
		help: 'Byparr or FlareSolverr, for sites behind Cloudflare',
		aliases: ['cloudflare', 'flaresolverr', 'byparr', '1337x', 'captcha', 'solver']
	},
	{
		id: 'usenet',
		section: 'downloaders',
		anchor: 'usenet',
		label: 'Usenet accounts',
		help: 'Servers, logins, connections',
		aliases: ['usenet servers', 'nntp', 'provider']
	},
	{
		id: 'connections',
		section: 'downloaders',
		anchor: 'usenet',
		label: 'Connections per usenet account',
		aliases: ['connection cap', 'account connection cap']
	},
	{
		id: 'tier',
		section: 'downloaders',
		anchor: 'usenet',
		label: 'Main or backup account',
		help: 'Priority tier',
		aliases: ['priority tier', 'backup', 'fill'],
		advanced: true
	},
	{
		id: 'backbone',
		section: 'downloaders',
		anchor: 'usenet',
		label: 'Usenet network',
		aliases: ['backbone'],
		advanced: true
	},
	{
		id: 'retention',
		section: 'downloaders',
		anchor: 'usenet',
		label: 'Retention, expiry and data allowance',
		aliases: ['retention', 'expires', 'quota', 'block'],
		advanced: true
	},
	{
		id: 'tls',
		section: 'downloaders',
		anchor: 'usenet',
		label: 'Encryption and certificates',
		aliases: ['tls', 'ssl', 'verify certificate', 'ipv6', 'ip preference'],
		advanced: true
	},
	{
		id: 'sab-import',
		section: 'downloaders',
		label: "Copy SABnzbd's servers",
		aliases: ['sabnzbd', 'import']
	},
	{
		id: 'debrid',
		section: 'downloaders',
		anchor: 'debrid',
		label: 'Debrid services',
		help: 'Real-Debrid, AllDebrid, Premiumize, TorBox',
		aliases: ['real-debrid', 'rd', 'torbox']
	},
	{
		id: 'public-trackers',
		section: 'downloaders',
		anchor: 'debrid',
		label: 'Add public torrent sites for streaming',
		aliases: ['setup public trackers']
	},
	{
		id: 'hash-index',
		section: 'downloaders',
		anchor: 'hash-index',
		label: 'Streaming hash index',
		help: 'Read public lists, import dumps or load a file',
		aliases: ['rarbg', 'tpb', 'yts', 'eztv', 'public lists', 'dmm', 'magnetdb', 'bootstrap'],
		advanced: true
	},
	{
		id: 'torrents',
		section: 'downloaders',
		anchor: 'torrents',
		label: 'Torrent streaming',
		help: 'What plays torrents, speed limits, seeding',
		aliases: ['torrent engine', 'transmission streaming', 'seed ratio', 'trackers']
	},
	{
		id: 'vpn',
		section: 'downloaders',
		anchor: 'vpn',
		label: 'VPN',
		help: 'WireGuard, and what goes through it',
		aliases: ['wireguard', 'surfshark', 'mullvad', 'proton', 'tunnel', 'port forwarding']
	},
	{
		id: 'apps',
		section: 'downloaders',
		anchor: 'apps',
		label: 'Download apps',
		help: 'Built-in engine, Transmission, SABnzbd',
		aliases: ['download clients', 'transmission', 'sabnzbd']
	},
	{
		id: 'delete-after-import',
		section: 'downloaders',
		anchor: 'apps',
		label: 'Remove once Kobbler has it',
		aliases: ['delete after import']
	},
	{
		id: 'default-app',
		section: 'downloaders',
		anchor: 'apps',
		label: 'Default download app',
		aliases: ['default client']
	},
	{
		id: 'rules',
		section: 'rules',
		label: 'Rules for picking releases',
		aliases: ['quality profiles', 'resolution']
	},
	{
		id: 'protocol',
		section: 'rules',
		label: 'Usenet or torrents first',
		aliases: ['protocol defaults', 'protocol priority']
	},
	{
		id: 'fakes',
		section: 'rules',
		label: 'Fakes',
		help: 'Shortest video kobload accepts',
		aliases: ['minimum length', 'runtime', 'short videos']
	},
	{ id: 'people', section: 'connections', label: 'People who can sign in', aliases: ['users'] },
	{ id: 'keys', section: 'connections', label: 'API keys', aliases: ['kobbler key'] },
	{ id: 'webhooks', section: 'connections', label: 'Webhooks' },
	{
		id: 'kobbler',
		section: 'connections',
		label: 'Kobbler',
		help: 'The key Kobbler uses and its live updates',
		aliases: ['nats', 'callback']
	},
	{
		id: 'media-types',
		section: 'rules',
		anchor: 'media-types',
		label: 'Media types and categories',
		help: 'Which site categories each kind searches',
		aliases: ['categories per kind', 'handler defaults'],
		advanced: true
	},
	{
		id: 'timing',
		section: 'rules',
		anchor: 'timing',
		label: 'Timing',
		help: 'How long and how often kobload keeps looking',
		aliases: ['upgrade window', 'upgrade hours', 'upgrade defaults'],
		advanced: true
	},
	{
		id: 'watch-folders',
		section: 'watch-folders',
		label: 'Watch folders',
		help: 'Folders kobload checks for files you drop in',
		aliases: ['watch directories', 'drop folder', 'blackhole'],
		advanced: true
	},
	{
		id: 'ai-matcher',
		section: 'ai-matcher',
		label: 'AI matcher',
		help: 'koblem reads hard release names',
		aliases: ['koblem', 'llm', 'ai'],
		advanced: true
	},
	{
		id: 'definitions',
		section: 'advanced',
		href: '/troubleshoot/definitions',
		label: 'Site definitions',
		help: 'Recipes for torrent sites',
		aliases: ['cardigann definitions', 'update definitions'],
		advanced: true
	},
	{
		id: 'logging',
		section: 'advanced',
		href: '/troubleshoot',
		label: 'Logging',
		help: 'What kobload records about searches, feeds and streams',
		aliases: ['recording', 'retention', 'debug log', 'decision log'],
		advanced: true
	},
	{
		id: 'advanced',
		section: 'advanced',
		label: 'Advanced settings',
		help: 'Everything for experts in one place',
		aliases: ['expert'],
		advanced: true
	}
];

export function searchHub(query: string, limit: number): HubHit[] {
	const words = query.toLowerCase().split(/\s+/).filter(Boolean);
	const score = (h: (typeof HUB_INDEX)[number]) => {
		const label = h.label.toLowerCase();
		const rest = [h.help ?? '', ...(h.aliases ?? [])].join(' ').toLowerCase();
		if (!words.every((w) => label.includes(w) || rest.includes(w))) return 0;
		return (
			words.filter((w) => label.includes(w)).length * 2 + (label.startsWith(words[0]) ? 1 : 0) + 1
		);
	};
	return HUB_INDEX.map((h) => [h, score(h)] as const)
		.filter(([, s]) => s > 0)
		.sort((a, b) => b[1] - a[1])
		.slice(0, limit)
		.map(([h]) => h);
}

export const hubHref = (h: HubHit) =>
	h.href ?? `/settings/${h.section}${h.anchor ? `#${h.anchor}` : ''}`;
export const hubPlace = (h: HubHit) =>
	h.href?.startsWith('/troubleshoot')
		? 'Troubleshoot'
		: `Settings · ${SETTINGS_SECTIONS[h.section]}`;
