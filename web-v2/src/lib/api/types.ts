// Shared shapes from redesign/kobload/api-contract.md. Fields marked there as
// "gains" are optional here until every deployed API sends them.

export type Kind =
	'movie' | 'tv' | 'sport' | 'book' | 'audiobook' | 'music' | 'game' | 'software' | 'other';
export type Tone = 'ok' | 'warn' | 'err' | 'live' | 'neutral';
/** The one status pill for an item. */
export type Pill = { label: string; tone: Tone };
/** href is a web-v2 route, e.g. "/downloads/<id>". */
export type Link = { label: string; href: string };
export type Look = 'classic' | 'v2';
export type Theme = 'dark' | 'light';

export type DownloadSpeed = {
	avg_bps: number;
	peak_bps?: number;
	live_bps?: number;
	spark: number[];
};

export type DownloadListItem = {
	id: string;
	name: string;
	protocol: string;
	status: string;
	progress: number | null;
	created_at: string;
	updated_at: string;
	error: string | null;
	download_client_id?: string | null;
	download_client_name?: string | null;
	external_id?: string | null;
	file_path?: string | null;
	callback_sent_at?: string | null;
	import_confirmed_at?: string | null;
	callback_attempts?: number;
	callback_last_attempt_at?: string | null;
	callback_error?: string | null;
	files_scan_error?: string | null;
	files_json?: DownloadFile[] | null;
	release_payload?: Record<string, unknown> | null;
	release_interpretation_json?: Record<string, unknown> | null;
	metadata?: Record<string, unknown>;
	client_progress?: { eta_time?: string; download_rate?: number; total_size?: number } | null;
	api_key_name?: string | null;
	watch_pattern_source_system?: string | null;
	watch_pattern_source_id?: string | null;
	title?: string;
	kind?: Kind;
	meta?: string;
	pill?: Pill;
	note?: { text: string; tone: Tone };
	speed?: DownloadSpeed;
	started_at?: string;
	finished_at?: string;
	duration_ms?: number;
	eta_ms?: number;
	related?: { upgrade_of?: string; replaced_by?: string; repeat_of?: string; repeats?: number };
};

export type DownloadFile = {
	id?: string;
	path?: string;
	relative_path?: string;
	name?: string;
	size: number;
};

export type DownloadPage = { items: DownloadListItem[]; next_cursor: string | null };

export type DownloadEvent = {
	id: string;
	event_type: string;
	message: string | null;
	details: unknown;
	created_at: string;
};

export type DownloadStreamEvent =
	| { type: 'snapshot'; downloads: DownloadListItem[] }
	| { type: 'created'; download: DownloadListItem }
	| { type: 'updated'; download: DownloadListItem };
export type DownloadView = 'now' | 'finished' | 'problems';

/** GET /downloads/{id}: the row itself (callback URL, raw payloads) plus the contract's additions. */
export type DownloadDetail = DownloadListItem & {
	source?: string;
	callback_url?: string;
	download_url?: string;
	speed?: DownloadSpeed & { samples: [number, number][] };
	providers?: { name: string; share: number }[];
};

export type StoryStepKind =
	| 'asked'
	| 'picked'
	| 'downloaded'
	| 'checked'
	| 'handed'
	| 'imported'
	| 'turned_down'
	| 'retried'
	| 'tidied'
	| 'paused'
	| 'cancelled';

export type StoryStep = {
	kind: StoryStepKind;
	at: string;
	until?: string;
	tone: Tone;
	title: string;
	body: string;
	chips?: { label: string; tone?: Tone }[];
	links?: Link[];
	event_ids: string[];
};

export type Story = {
	steps: StoryStep[];
	problem?: {
		what: string;
		did: string;
		you_can: string;
		actions: { label: string; action: string }[];
	};
	release?: { name: string; fields: [string, string][] };
	files: { name: string; size: number; kind: string }[];
	same_title: { id: string; title: string; pill: Pill; at: string }[];
};

export type SpeedRange = 'today' | '7d' | '30d';

export type SpeedSeries = {
	avg_bps: number;
	peak_bps: number;
	active_minutes: number;
	curve: number[];
};

export type TrafficTotals = {
	download_bytes: number;
	stream_bytes: number;
	background_bytes: number;
};

export type UsenetTraffic = {
	range: SpeedRange;
	downloads: SpeedSeries;
	streams: SpeedSeries;
	engine: (TrafficTotals & { started_at: string }) | null;
	accounts: {
		server_id: string;
		name?: string;
		host?: string;
		today: TrafficTotals;
		last_30_days: TrafficTotals;
		quota_used_bytes?: number;
		since_start?: TrafficTotals;
	}[];
};

export type Overview = {
	headline: string;
	sub: string;
	paused?: PauseState;
	active: DownloadListItem[];
	queued: DownloadListItem[];
	streams: { title: string; kind: Kind; source: string; position_ms?: number; live_bps?: number }[];
	needs_look: {
		items: {
			id: string;
			kind: 'missed' | 'doubtful';
			title: string;
			pill: Pill;
			body: string;
			action: Link;
		}[];
		total: number;
	};
	days: { date: string; bytes: number; streamed: number; finished: number; failed: number }[];
	speed: SpeedSeries & { range: SpeedRange; streams: SpeedSeries };
	recent: { at: string; tone: Tone; text: string; sub: string; href: string }[];
	connections: {
		area: 'usenet' | 'sources' | 'debrid' | 'kobbler';
		summary: string;
		pill: Pill;
		href: string;
	}[];
};

export type PauseState = { paused: boolean; until?: string };

export type StreamOutcome = 'playing' | 'played' | 'failed';

export type StreamPlay = {
	id: string;
	title: string;
	kind: Kind;
	source: string;
	quality?: string;
	started_in_ms?: number;
	plays: number;
	played_at: string[];
	outcome: StreamOutcome;
	reason?: string;
	options_ranked?: number;
	options_tried?: number;
	search_id?: string;
	pill: Pill;
	speed?: { bytes: number; avg_bps: number; peak_bps: number };
};

export type StreamPage = { items: StreamPlay[]; next?: string };
export type StreamDetail = StreamPlay & { steps: StoryStep[] };

export type Preferences = { ui: Look; theme?: Theme; advanced?: boolean };
export type Me = { id: string; email: string; preferences: Preferences };

export type CatalogKind = 'usenet' | 'indexer' | 'torrent_site' | 'debrid' | 'app';

export type CatalogEntry = {
	id: string;
	name: string;
	kind: string;
	network?: string;
	/** Torrent sites: the definition's site type (public, private, semi-private). */
	access?: string;
	blurb: string;
	prefill: Record<string, unknown>;
	needs: { key: string; label: string; secret: boolean; help?: string; help_url?: string }[];
	limits?: { connections?: number; api_daily?: number };
};

export type ConnectCheck = {
	ok: boolean;
	ticks: { ok: boolean; title: string; body?: string }[];
	detected: Record<string, unknown>;
};

/** POST /connect/import/sabnzbd {client_id}: SABnzbd's servers, passwords left out (SAB masks them). */
export type SabImportOffer = {
	servers: {
		host: string;
		port: number;
		tls: boolean;
		username: string;
		connections: number;
		name?: string;
		already_added: boolean;
	}[];
};

export type WantState =
	'looking' | 'holding' | 'not_out' | 'downloading' | 'improving' | 'have' | 'paused';

export type NameSpan = { text: string; state: 'matched' | 'unplaced' | 'plain' };

export type HealthCheck = {
	area: string;
	tone: Tone;
	title: string;
	body: string;
	fix?: { label: string; action: string };
};
export type Health = { checked_at: string; checks: HealthCheck[] };

export type SettingsSectionId = 'sources' | 'downloaders' | 'rules' | 'connections';

export type SettingsSummary = {
	sections: {
		id: SettingsSectionId;
		rows: {
			id: string;
			href: string;
			title: string;
			sub: string;
			pill?: Pill;
			usage?: { used: number; max: number };
		}[];
	}[];
};

/** usenet-proto's EngineActivity, tagged by `kind`. */
export type UsenetActivity =
	| {
			kind:
				'idle' | 'downloading' | 'streaming' | 'downloads_waiting_for_stream' | 'paused_low_disk';
	  }
	| { kind: 'provider_failing'; host: string };

/** Only the fields the shell reads; the engine page types the rest. */
export type UsenetStatus =
	| { engine: 'not_configured' | 'unavailable' }
	| {
			engine: 'available';
			status: { activity: UsenetActivity; speed_bps: number | null } & Record<string, unknown>;
	  };
