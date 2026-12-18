import type { Interpreted } from '#lib/api/tools.js';

export const MEDIA_KINDS = [
	{ value: 'movies', label: 'Film' },
	{ value: 'tv', label: 'Show' },
	{ value: 'music', label: 'Music' },
	{ value: 'ebooks', label: 'Book' },
	{ value: 'audiobooks', label: 'Audiobook' }
];

const KIND: Record<string, string> = {
	movie: 'Film',
	tv: 'TV episode',
	book: 'Book',
	audiobook: 'Audiobook',
	music: 'Music',
	game: 'Game',
	software: 'Software',
	sport: 'Sport',
	xxx: 'Adult',
	unknown: "Couldn't tell"
};

const EXTRAS: [string, string][] = [
	['is_repack', 'Repack'],
	['is_proper', 'Proper'],
	['is_real', 'REAL'],
	['is_remux', 'Untouched disc copy'],
	['is_dolby_vision', 'Dolby Vision'],
	['is_hdr10plus', 'HDR10+'],
	['is_hdr10', 'HDR10'],
	['is_hdr', 'HDR'],
	['is_atmos', 'Atmos'],
	['is_dtsx', 'DTS:X'],
	['is_internal', 'Internal'],
	['is_hardcoded_subs', 'Subtitles burned in'],
	['is_nuked', 'Withdrawn by its group'],
	['is_3d', '3D']
];

const pad = (n: number) => String(n).padStart(2, '0');
const s = (v: unknown) =>
	typeof v === 'string' && v ? v : typeof v === 'number' ? String(v) : undefined;

/** "How kobload reads it": plain field names in a fixed order, only what was found. */
export function readName(r: Interpreted): [string, string][] {
	const { media, quality } = r.parsed;
	const out: [string, string][] = [['What', KIND[media.type] ?? media.type]];
	out.push(['Title', s(media.show_name) ?? s(media.title) ?? r.parsed.title]);
	if (s(media.year)) out.push(['Year', s(media.year)!]);
	const eps = Array.isArray(media.episodes) ? (media.episodes as number[]) : [];
	if (typeof media.season === 'number') {
		out.push([
			eps.length ? 'Episode' : 'Season',
			eps.length
				? `S${pad(media.season)}${eps.map((e) => 'E' + pad(e)).join('')}`
				: `${media.season}${media.is_pack ? ', the whole season' : ''}`
		]);
	}
	if (s(media.episode_title)) out.push(['Episode title', s(media.episode_title)!]);
	if (s(media.air_date)) out.push(['Aired', s(media.air_date)!]);
	if (s(media.edition)) out.push(['Edition', s(media.edition)!]);
	for (const [k, label] of [
		['resolution', 'Picture'],
		['source', 'Source'],
		['streaming_service', 'From'],
		['codec', 'Video'],
		['audio', 'Sound'],
		['language', 'Language']
	] as const)
		if (s(quality[k])) out.push([label, s(quality[k])!]);
	const extras = EXTRAS.filter(([k]) => quality[k] === true).map(([, l]) => l);
	if (extras.length) out.push(['Extras', extras.join(', ')]);
	const group = r.parsed.release_group ?? s(quality.release_group);
	if (group) out.push(['Group', group]);
	out.push(['How sure', `${Math.round(r.parsed.confidence * 100)}%`]);
	return out;
}
