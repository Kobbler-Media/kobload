import type { MediaWant } from '#lib/api/wanted.js';
import { rulesKind } from './find.js';

export type DetailField = { key: string; label: string; required?: boolean; number?: boolean };

const TITLE: DetailField = { key: 'title', label: 'Title', required: true };
const YEAR: DetailField = { key: 'year', label: 'Year', number: true };
const text = (key: string, label: string): DetailField => ({ key, label });
const COMIC = [
	TITLE,
	text('series', 'Series'),
	{ key: 'issue', label: 'Issue', number: true },
	YEAR
];

/** What a search can be told, per media type key, beyond the words typed. */
export const DETAILS: Record<string, DetailField[]> = {
	tv: [
		{ key: 'show_name', label: 'Show', required: true },
		{ key: 'season', label: 'Season', required: true },
		text('episode', 'Episode'),
		YEAR
	],
	movies: [TITLE, YEAR],
	ebooks: [TITLE, text('author', 'Author'), text('isbn', 'ISBN')],
	audiobooks: [TITLE, text('author', 'Author'), text('narrator', 'Narrator')],
	music: [{ key: 'artist', label: 'Artist', required: true }, text('album', 'Album'), YEAR],
	games: [TITLE, text('platform', 'Platform'), YEAR],
	software: [
		{ key: 'name', label: 'Name', required: true },
		text('version', 'Version'),
		text('platform', 'Platform')
	],
	comics: COMIC,
	misc: COMIC
};

const WANT_KIND: Record<string, string> = {
	movies: 'movie',
	ebooks: 'book',
	audiobooks: 'audiobook',
	music: 'music',
	games: 'game',
	software: 'software',
	comics: 'comic',
	misc: 'comic'
};

export type Details = Record<string, string | number | null | undefined>;

const filled = (v: Details[string]) => String(v ?? '').trim();

export const hasDetails = (mediaType: string, d: Details) =>
	(DETAILS[mediaType] ?? []).some((f) => filled(d[f.key]));

/** The want the filled-in fields describe; null while a required one is empty. */
export function detailsWant(
	mediaType: string,
	d: Details,
	rulesId: string | null
): MediaWant | null {
	const fields = DETAILS[mediaType];
	if (!fields || fields.some((f) => f.required && !filled(d[f.key]))) return null;
	const kind =
		mediaType === 'tv' ? (filled(d.episode) ? 'tv_episode' : 'tv_season') : WANT_KIND[mediaType];
	const values = fields
		.filter((f) => !(kind === 'tv_season' && f.key === 'episode'))
		.map((f) => {
			const v = filled(d[f.key]);
			return [f.key, v ? (f.number ? Number(v) : v) : null];
		});
	return {
		kind,
		...Object.fromEntries(values),
		...(rulesKind(mediaType) ? { quality_profile_id: rulesId } : {})
	};
}
