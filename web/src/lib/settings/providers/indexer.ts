import type { DownloadClient } from '#lib/api/clients.js';
import type {
	DebridMode,
	Definition,
	IndexerHandler,
	IndexerInput,
	IndexerSource,
	SearchMode,
	TrackerAccess
} from '#lib/api/indexers.js';
import type { Pill } from '#lib/api/types.js';

/** Handlers whose fields the editor knows; the rest draw theirs from the handler's schema. */
export const FIXED_HANDLERS = ['prowlarr', 'newznab', 'torznab', 'cardigann'];
export const FALLBACK_HANDLERS: IndexerHandler[] = [
	{ id: 'prowlarr', name: 'Prowlarr', config_schema: {} },
	{ id: 'newznab', name: 'Newznab', config_schema: {} },
	{ id: 'torznab', name: 'Torznab', config_schema: {} },
	{ id: 'cardigann', name: 'Cardigann', config_schema: {} },
	{ id: 'mam', name: 'MyAnonaMouse', config_schema: {} },
	{ id: 'torrentday', name: 'TorrentDay', config_schema: {} }
];

export const SEARCH_MODES: { value: SearchMode; label: string }[] = [
	{ value: 'full', label: 'Everything' },
	{ value: 'rss_only', label: 'New releases only' },
	{ value: 'backlog_only', label: 'Searching only' }
];

export const DEBRID_MODES: { value: DebridMode; label: string }[] = [
	{ value: 'never', label: 'Never' },
	{ value: 'always', label: 'Streaming only' },
	{ value: 'both', label: 'Both' }
];

/** The first choice says what going by the feed comes to right now. */
export function accessOptions(
	said: TrackerAccess | null | undefined
): { value: TrackerAccess | ''; label: string }[] {
	return [
		{ value: '', label: said === 'private' ? 'Automatic (private)' : 'Automatic (public)' },
		{ value: 'public', label: 'Public' },
		{ value: 'private', label: 'Private' }
	];
}

/** The apps that can take what this site lists. A Prowlarr connection lists both kinds. */
export function appsFor(
	d: Pick<IndexerDraft, 'handler_type' | 'download_client_id'>,
	clients: DownloadClient[]
): { value: string; label: string }[] {
	if (d.handler_type === 'prowlarr') return [];
	const protocol = d.handler_type === 'newznab' ? 'usenet' : 'torrent';
	const fits = clients.filter(
		(c) => c.protocol === protocol && (c.enabled || c.id === d.download_client_id)
	);
	if (fits.length < 2 && !d.download_client_id) return [];
	return [
		{ value: '', label: 'Automatic' },
		...fits.map((c) => ({ value: c.id, label: c.enabled ? c.name : `${c.name} (off)` }))
	];
}

export function isPrivateSite(
	d: Pick<IndexerDraft, 'handler_type' | 'access'>,
	siteType: string | null | undefined,
	said: TrackerAccess | null | undefined
): boolean {
	if (d.handler_type === 'cardigann') return !!siteType && siteType !== 'public';
	if (d.handler_type === 'torznab') return (d.access || said) === 'private';
	return ['mam', 'torrentday'].includes(d.handler_type);
}

export type IndexerDraft = {
	name: string;
	handler_type: string;
	base_url: string;
	api_key: string;
	/** Empty goes by the feed. */
	access: TrackerAccess | '';
	definition: string;
	settings: Record<string, string>;
	poll_interval_minutes: number;
	dynamic: Record<string, string>;
	media_type_ids: string[];
	category_ids: string[];
	priority: number;
	seed_ratio: number | null;
	seed_hours: number | null;
	/** Empty lets kobload pick. */
	download_client_id: string;
	skip_vpn: boolean;
	search_mode: SearchMode;
	debrid_mode: DebridMode;
	auto_throttle: boolean;
	api_limit_daily: number | null;
	enabled: boolean;
};

const s = (v: unknown) => (v == null ? '' : String(v));

export function indexerDraft(
	src?: IndexerSource | null,
	prefill: Record<string, unknown> = {},
	name = ''
): IndexerDraft {
	const cfg = (src?.handler_config ?? prefill) as Record<string, unknown>;
	const handler = src?.handler_type ?? (s(prefill.handler_type) || 'newznab');
	const dynamic: Record<string, string> = {};
	if (!FIXED_HANDLERS.includes(handler))
		for (const [k, v] of Object.entries(cfg)) if (k !== 'handler_type') dynamic[k] = s(v);
	return {
		name: src?.name ?? name,
		handler_type: handler,
		base_url: s(cfg.base_url),
		api_key: s(cfg.api_key),
		access: cfg.access === 'public' || cfg.access === 'private' ? cfg.access : '',
		definition: s(cfg.definition),
		settings: { ...((cfg.settings as Record<string, string>) ?? {}) },
		poll_interval_minutes: Number(cfg.poll_interval_minutes ?? 15) || 15,
		dynamic,
		media_type_ids: src?.media_type_ids ?? [],
		category_ids: (src?.category_ids ?? []).map(String),
		priority: src?.priority ?? 0,
		seed_ratio: src?.seed_ratio ?? null,
		seed_hours: src?.seed_time_minutes == null ? null : +(src.seed_time_minutes / 60).toFixed(2),
		download_client_id: src?.download_client_id ?? '',
		skip_vpn: src?.skip_vpn ?? false,
		search_mode: src?.search_mode ?? 'full',
		debrid_mode: src?.debrid_mode ?? ((s(prefill.debrid_mode) || 'never') as DebridMode),
		auto_throttle: src?.auto_throttle ?? true,
		api_limit_daily: src?.api_limit_daily ?? null,
		enabled: src?.enabled ?? true
	};
}

/** Skipping the VPN was agreed to for one app, so it does not come back with a later choice. */
export const withApp = (d: IndexerDraft, app: string): IndexerDraft => ({
	...d,
	download_client_id: app,
	skip_vpn: false
});

/** Where a catalogue "needs" key lives in the draft: a site definition's own setting, a top-level field, or a schema field. */
export function needValue(d: IndexerDraft, key: string): string {
	if (d.handler_type === 'cardigann') return d.settings[key] ?? '';
	if (key === 'api_key' || key === 'base_url') return d[key];
	return d.dynamic[key] ?? '';
}

export function setNeed(d: IndexerDraft, key: string, value: string): IndexerDraft {
	if (d.handler_type === 'cardigann') return { ...d, settings: { ...d.settings, [key]: value } };
	if (key === 'api_key' || key === 'base_url') return { ...d, [key]: value };
	return { ...d, dynamic: { ...d.dynamic, [key]: value } };
}

export function usesSchema(handlerType: string, handlers: IndexerHandler[]): boolean {
	return (
		!FIXED_HANDLERS.includes(handlerType) &&
		!!handlers.find((h) => h.id === handlerType)?.config_schema.fields?.length
	);
}

/** Fill in a definition's own settings and a handler's schema defaults, keeping typed values. */
export function withDefaults(
	d: IndexerDraft,
	defs: Definition[],
	handlers: IndexerHandler[]
): IndexerDraft {
	const next = { ...d, settings: { ...d.settings }, dynamic: { ...d.dynamic } };
	if (d.handler_type === 'cardigann') {
		const def = defs.find((x) => x.name === d.definition);
		for (const st of def?.settings ?? []) {
			if (st.setting_type.startsWith('info')) continue;
			if (!(st.name in next.settings)) next.settings[st.name] = st.default ?? '';
		}
		if (def && !next.name.trim()) next.name = def.name;
	}
	for (const f of handlers.find((h) => h.id === d.handler_type)?.config_schema.fields ?? [])
		if (!(f.name in next.dynamic) && f.default !== undefined) next.dynamic[f.name] = s(f.default);
	return next;
}

export function handlerConfig(
	d: IndexerDraft,
	handlers: IndexerHandler[]
): Record<string, unknown> {
	if (usesSchema(d.handler_type, handlers)) return { ...d.dynamic };
	switch (d.handler_type) {
		case 'prowlarr':
			return { base_url: d.base_url.trim(), api_key: d.api_key.trim() };
		case 'newznab':
		case 'torznab':
			return {
				base_url: d.base_url.trim(),
				api_key: d.api_key.trim() || undefined,
				poll_interval_minutes: d.poll_interval_minutes || 15,
				...(d.handler_type === 'torznab' && d.access ? { access: d.access } : {})
			};
		case 'cardigann':
			return {
				definition: d.definition,
				settings: d.settings,
				poll_interval_minutes: d.poll_interval_minutes || 15
			};
		default:
			return { ...d.dynamic };
	}
}

export function indexerPayload(d: IndexerDraft, handlers: IndexerHandler[]): IndexerInput {
	const cats = d.category_ids.map((c) => parseInt(c.trim(), 10)).filter((n) => !Number.isNaN(n));
	return {
		name: d.name.trim(),
		handler_type: d.handler_type,
		handler_config: handlerConfig(d, handlers),
		category_ids: cats.length ? cats : null,
		media_type_ids: d.media_type_ids.length ? d.media_type_ids : undefined,
		enabled: d.enabled,
		priority: Number(d.priority) || 0,
		seed_ratio: d.seed_ratio ?? null,
		seed_time_minutes: d.seed_hours == null ? null : Math.round(d.seed_hours * 60),
		download_client_id: d.download_client_id || null,
		skip_vpn: d.skip_vpn,
		search_mode: d.search_mode,
		debrid_mode: d.debrid_mode,
		auto_throttle: d.auto_throttle,
		api_limit_daily: d.api_limit_daily ?? null
	};
}

export function indexerProblem(d: IndexerDraft, handlers: IndexerHandler[]): string {
	if (!d.name.trim()) return 'Give it a name.';
	if (['prowlarr', 'newznab', 'torznab'].includes(d.handler_type) && !d.base_url.trim())
		return 'Type the address.';
	if (d.handler_type === 'prowlarr' && !d.api_key.trim()) return 'Type the API key.';
	if (d.handler_type === 'cardigann' && !d.definition) return 'Pick the site.';
	if (usesSchema(d.handler_type, handlers)) {
		const missing = (
			handlers.find((h) => h.id === d.handler_type)?.config_schema.fields ?? []
		).filter((f) => f.required && !d.dynamic[f.name]?.trim());
		if (missing.length) return `Fill in ${missing.map((f) => f.label).join(', ')}.`;
	}
	return '';
}

/** Only these handlers have a test call; the rest are checked by /connect/check or on save. */
export const TESTABLE = ['prowlarr', 'mam', 'torrentday'];

/** Which secret to replace when a site turns the stored sign-in away. */
export function credentialName(handlerType: string): string {
	if (handlerType === 'mam') return 'MAM ID cookie';
	if (handlerType === 'torrentday') return 'cookie';
	return 'API key';
}

export function authNotice(
	src: Pick<IndexerSource, 'name' | 'handler_type' | 'auth_failed_at'>
): string | null {
	if (!src.auth_failed_at) return null;
	const when = new Date(src.auth_failed_at).toLocaleString();
	return `${src.name} turned the saved sign-in away on ${when}. Trying again won't help: open it and paste a fresh ${credentialName(src.handler_type)}.`;
}

export function indexerPill(src: IndexerSource, now = Date.now()): Pill {
	if (src.auth_failed_at || src.health_status === 'auth_failed')
		return { label: 'Sign-in expired', tone: 'err' };
	if (!src.enabled) return { label: 'Off', tone: 'neutral' };
	if (src.health_status === 'unhealthy') return { label: 'Failing', tone: 'err' };
	if (src.health_status === 'degraded') return { label: 'Having trouble', tone: 'warn' };
	if (src.rate_limited_until && Date.parse(src.rate_limited_until) > now)
		return { label: 'Resting', tone: 'warn' };
	return { label: 'Working', tone: 'ok' };
}

const KIND_LABEL: Record<string, string> = {
	prowlarr: 'Prowlarr',
	prowlarr_rss: 'Prowlarr feed',
	newznab: 'Usenet index',
	torznab: 'Torrent index',
	cardigann: 'Torrent site',
	mam: 'Private tracker',
	torrentday: 'Private tracker'
};

export const indexerKind = (handlerType: string) => KIND_LABEL[handlerType] ?? 'Place to search';

export function indexerSub(
	src: IndexerSource,
	mediaTypeNames: Record<string, string> = {}
): string {
	const parts = [indexerKind(src.handler_type)];
	const kinds = src.media_type_ids.map((id) => mediaTypeNames[id]).filter(Boolean);
	if (kinds.length) parts.push(`searches ${kinds.join(', ').toLowerCase()}`);
	if (src.debrid_mode === 'always') parts.push('streaming only');
	if (!src.enabled && src.last_check_at)
		parts.push(`turned off, last checked ${new Date(src.last_check_at).toLocaleDateString()}`);
	return parts.join(' · ');
}

export const indexerUsage = (src: IndexerSource) =>
	src.api_limit_daily ? { used: src.api_calls_today, max: src.api_limit_daily } : undefined;

/** prowlarr_rss feeds are Prowlarr's children: they are listed under it, not on their own. */
export const visibleIndexers = (all: IndexerSource[]) =>
	all.filter((x) => x.handler_type !== 'prowlarr_rss');

export function prowlarrFeeds(prowlarr: IndexerSource, all: IndexerSource[]): number {
	const base = prowlarr.handler_config.base_url;
	if (!base) return 0;
	return all.filter((x) => x.handler_type === 'prowlarr_rss' && x.handler_config.base_url === base)
		.length;
}

export function migrationLabel(item: {
	status: { type: string; reason?: string; fields?: string[] };
	existing_source_name: string | null;
}): string {
	switch (item.status.type) {
		case 'will_create':
			return 'New';
		case 'already_exists':
			return `Already here as ${item.existing_source_name ?? 'another site'}`;
		case 'unsupported':
			return `Can't move: ${item.status.reason ?? 'not supported'}`;
		case 'missing_fields':
			return `Needs ${(item.status.fields ?? []).join(', ')}`;
		default:
			return 'Unknown';
	}
}
