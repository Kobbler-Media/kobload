import type { QualityProfile } from '#lib/api/quality.js';

export type Option = { value: string; label: string };

const KIND_GROUPS: { kind: string; label: string }[] = [
	{ kind: 'tv', label: 'TV' },
	{ kind: 'movie', label: 'Movies' }
];

export const KIND_LABEL: Record<string, string> = { tv: 'TV', movie: 'movies' };

export function groupByKind<T extends { media_kind: string; name: string }>(
	items: T[]
): { kind: string; label: string; items: T[] }[] {
	const byName = (a: T, b: T) => a.name.localeCompare(b.name, undefined, { numeric: true });
	const groups = KIND_GROUPS.map((g) => ({
		...g,
		items: items.filter((p) => p.media_kind === g.kind).sort(byName)
	}));
	const known = new Set(KIND_GROUPS.map((g) => g.kind));
	groups.push({
		kind: 'other',
		label: 'Other',
		items: items.filter((p) => !known.has(p.media_kind)).sort(byName)
	});
	return groups.filter((g) => g.items.length > 0);
}

export const RESOLUTIONS: Option[] = [
	{ value: '480p', label: '480p' },
	{ value: '720p', label: '720p' },
	{ value: '1080p', label: '1080p' },
	{ value: '2160p', label: '4K' }
];

const resLabel = (v: string) => RESOLUTIONS.find((r) => r.value === v)?.label ?? v;

export const ANY = 'any';

/** The plain "Picture" choice is the highest picture we take. */
export function pictureOptions(current: string | null): Option[] {
	const opts = RESOLUTIONS.filter((r) => r.value !== '480p').concat({ value: ANY, label: 'Any' });
	if (current && !opts.some((o) => o.value === current))
		opts.unshift({ value: current, label: resLabel(current) });
	return opts;
}

export const pictureOf = (p: Pick<QualityProfile, 'max_resolution'>) => p.max_resolution ?? ANY;
export const pictureToMax = (v: string) => (v === ANY ? null : v);

export const SOURCES: Option[] = [
	{ value: 'web-dl', label: 'Web download' },
	{ value: 'webrip', label: 'Web rip' },
	{ value: 'bluray', label: 'Blu-ray' },
	{ value: 'hdtv', label: 'HDTV' },
	{ value: 'dvd', label: 'DVD' }
];
export const CODECS: Option[] = [
	{ value: 'x265', label: 'H.265' },
	{ value: 'x264', label: 'H.264' },
	{ value: 'av1', label: 'AV1' },
	{ value: 'xvid', label: 'XviD' }
];
export const AUDIO: Option[] = [
	{ value: 'atmos', label: 'Atmos' },
	{ value: 'truehd', label: 'TrueHD' },
	{ value: 'dts', label: 'DTS' },
	{ value: 'ddp', label: 'DD+' },
	{ value: 'dd', label: 'Dolby Digital' },
	{ value: 'aac', label: 'AAC' },
	{ value: 'flac', label: 'FLAC' },
	{ value: 'mp3', label: 'MP3' }
];
export const LANGUAGES: Option[] = [
	'english',
	'multi',
	'french',
	'german',
	'spanish',
	'italian',
	'russian',
	'korean',
	'japanese',
	'chinese',
	'hindi',
	'arabic',
	'portuguese',
	'dutch',
	'swedish',
	'danish',
	'norwegian',
	'finnish',
	'polish',
	'czech',
	'hungarian',
	'turkish'
].map((v) => ({
	value: v,
	label: v === 'multi' ? 'Several languages' : v[0].toUpperCase() + v.slice(1)
}));

/** Known choices plus whatever the server already holds, so nothing saved is hidden. */
export function withValues(options: Option[], values: string[]): Option[] {
	const extra = values
		.filter((v) => !options.some((o) => o.value === v))
		.map((v) => ({ value: v, label: v }));
	return [...options, ...extra];
}

export const CINEMA = ['cam', 'ts', 'telecine'];

export const skipsCinema = (sources: string[]) => CINEMA.every((s) => sources.includes(s));

export function setCinema(sources: string[], on: boolean): string[] {
	const rest = sources.filter((s) => !CINEMA.includes(s));
	return on ? [...CINEMA, ...rest] : rest;
}

const SUBS = 'flag:hardcoded-subs';
const REMUX = 'flag:remux';

/** "Never take" mixes rejected sources with the two reject switches, as the board draws them. */
export const NEVER_TAKE: Option[] = [
	{ value: 'cam', label: 'CAM' },
	{ value: 'ts', label: 'TS' },
	{ value: 'telecine', label: 'Telecine' },
	{ value: 'hdtv', label: 'HDTV' },
	{ value: 'dvd', label: 'DVD' },
	{ value: SUBS, label: 'Hardcoded subtitles' },
	{ value: REMUX, label: 'Remux' }
];

type NeverFields = Pick<
	QualityProfile,
	'rejected_sources' | 'reject_hardcoded_subs' | 'reject_remux'
>;

export function neverTake(p: NeverFields): string[] {
	return [
		...p.rejected_sources,
		...(p.reject_hardcoded_subs ? [SUBS] : []),
		...(p.reject_remux ? [REMUX] : [])
	];
}

export function fromNeverTake(values: string[]): NeverFields {
	return {
		rejected_sources: values.filter((v) => v !== SUBS && v !== REMUX),
		reject_hardcoded_subs: values.includes(SUBS),
		reject_remux: values.includes(REMUX)
	};
}

const labelOf = (options: Option[], v: string) => options.find((o) => o.value === v)?.label ?? v;

function pictureRange(min: string | null, max: string | null): string {
	if (min && max)
		return min === max ? `only ${resLabel(min)}` : `${resLabel(min)} to ${resLabel(max)}`;
	if (max) return `up to ${resLabel(max)}`;
	if (min) return `${resLabel(min)} or better`;
	return 'any picture';
}

/** The number typed for the target size; null when it's left empty. */
export function parseTarget(typed: string | number | null): number | null {
	if (typed === null || String(typed).trim() === '') return null;
	const n = Number(typed);
	if (!Number.isFinite(n) || n <= 0) throw new Error('The size to aim for has to be above 0.');
	return n;
}

/** What a target size comes to for something people know the length of. */
export function targetExample(typed: string | number | null, mediaKind: string): string {
	const perHour = Number(typed);
	if (!perHour || !Number.isFinite(perHour) || perHour < 0) return '';
	const gb = (hours: number) => Number((perHour * hours).toFixed(1));
	return mediaKind === 'tv'
		? `About ${gb(0.75)} GB for a 45-minute episode.`
		: `About ${gb(2)} GB for a 2-hour film.`;
}

/** One line under a rule set's name. */
export function rulesSummary(p: QualityProfile): string {
	const parts = [pictureRange(p.min_resolution, p.max_resolution)];
	if (p.preferred_sources.length)
		parts.push(
			`prefers ${p.preferred_sources
				.slice(0, 2)
				.map((s) => labelOf(SOURCES, s))
				.join(', ')}`
		);
	if (skipsCinema(p.rejected_sources)) parts.push('skips cinema recordings');
	if (p.upgrade_cutoff_score !== null) parts.push(`stops improving at ${p.upgrade_cutoff_score}`);
	if (p.target_gb_per_hour !== null) parts.push(`about ${p.target_gb_per_hour} GB an hour`);
	const s = parts.join(' · ');
	return s[0].toUpperCase() + s.slice(1);
}

export function formatMinutes(min: number | null): string {
	if (!min) return 'straight away';
	const d = Math.floor(min / 1440);
	const h = Math.floor((min % 1440) / 60);
	const m = min % 60;
	const parts = [d && `${d} day${d === 1 ? '' : 's'}`, h && `${h}h`, m && `${m}m`].filter(Boolean);
	return parts.join(' ');
}

export function formatWindow(hours: number): string {
	if (hours <= 0) return 'Never';
	if (hours % 168 === 0) return hours === 168 ? '1 week' : `${hours / 168} weeks`;
	if (hours % 24 === 0) return hours === 24 ? '1 day' : `${hours / 24} days`;
	return `${hours} hours`;
}

export const WINDOW_CHOICES = [0, 168, 720, 2160];

export const DELAY_CHOICES = [0, 15, 30, 60, 120, 150, 360, 720, 1440];
export const MIN_VIDEO_CHOICES = [0, 2, 5, 10, 15];

export type Order = 'usenet' | 'torrent' | 'none';

export const ORDER_OPTIONS: { value: Order; label: string }[] = [
	{ value: 'usenet', label: 'Usenet first' },
	{ value: 'torrent', label: 'Torrents first' },
	{ value: 'none', label: 'No preference' }
];

export function orderOf(priority: string[]): Order {
	return priority[0] === 'usenet' ? 'usenet' : priority[0] === 'torrent' ? 'torrent' : 'none';
}

export function orderToPriority(o: Order): string[] {
	return o === 'usenet' ? ['usenet', 'torrent'] : o === 'torrent' ? ['torrent', 'usenet'] : [];
}

const NAMES: Record<string, string> = { usenet: 'usenet', torrent: 'torrents' };

export function orderSentence(priority: string[], delay: number | null): string {
	const o = orderOf(priority);
	if (o === 'none') return 'No preference: whichever turns up first';
	const first = NAMES[o];
	const then = NAMES[o === 'usenet' ? 'torrent' : 'usenet'];
	const lead = first[0].toUpperCase() + first.slice(1);
	return delay
		? `${lead} first, ${then} after ${formatMinutes(delay)}`
		: `${lead} first, ${then} straight after`;
}
