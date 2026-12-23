import type { ApiKey } from '#lib/api/keys.js';
import { kobblerKey } from '#lib/settings/connections/connections.js';
import { needsKey } from '#lib/settings/providers/debrid.js';
import type { QualityProfile, QualityProfileInput } from '#lib/api/quality.js';

export type Way = 'usenet' | 'torrents' | 'debrid';

export const STEPS = [
	{ id: 'ways', title: 'How you get things', sub: 'Usenet, torrents, debrid' },
	{ id: 'accounts', title: 'Your accounts', sub: 'Sign in to the ones you picked' },
	{ id: 'search', title: 'Where to search', sub: 'Indexes and sites' },
	{ id: 'kobbler', title: 'Connect Kobbler', sub: 'So it can ask for things' },
	{ id: 'taste', title: 'What you like', sub: 'Quality, in plain words' }
] as const;

export type StepId = (typeof STEPS)[number]['id'];

export type Have = {
	servers: number;
	debrid: { provider_type: string }[];
	torrentApps: number;
	indexers: number;
	keys: ApiKey[];
	tasteChosen: boolean;
};

/** Guess the ways from what is already set up, so a rerun (or an installer) starts ticked. */
export function waysFrom(h: Have): Way[] {
	const ways: Way[] = [];
	if (h.servers > 0) ways.push('usenet');
	if (h.torrentApps > 0) ways.push('torrents');
	if (h.debrid.some((d) => needsKey(d.provider_type))) ways.push('debrid');
	return ways;
}

/** Steps the installer or an earlier run already did. */
export function done(h: Have, ways: Way[]): Record<StepId, boolean> {
	const accounts =
		ways.length > 0 &&
		(!ways.includes('usenet') || h.servers > 0) &&
		(!ways.includes('debrid') || h.debrid.some((d) => needsKey(d.provider_type))) &&
		(!ways.includes('torrents') || h.torrentApps > 0);
	return {
		ways: ways.length > 0,
		accounts,
		search: h.indexers > 0,
		kobbler: !!kobblerKey(h.keys)?.last_used_at,
		taste: h.tasteChosen
	};
}

/** The first step still to do, so a rerun opens where it matters. */
export function firstOpen(d: Record<StepId, boolean>): number {
	const i = STEPS.findIndex((s) => !d[s.id]);
	return i === -1 ? STEPS.length - 1 : i;
}

export type Taste = 'good' | 'best' | 'small';

export const TASTES: { value: Taste; label: string; sub: string }[] = [
	{
		value: 'good',
		label: 'Good: 1080p',
		sub: 'Sharp on any TV, sensible file sizes. Most people pick this.'
	},
	{
		value: 'best',
		label: 'Best: 4K',
		sub: 'The best picture there is, when it exists. Big files.'
	},
	{
		value: 'small',
		label: 'Small files',
		sub: '720p to 1080p, no huge remuxes. Easy on disk space.'
	}
];

const TASTE_CHANGES: Record<Taste, Partial<QualityProfileInput>> = {
	good: { min_resolution: '720p', max_resolution: '1080p', reject_remux: false },
	best: { min_resolution: '1080p', max_resolution: '2160p', reject_remux: false },
	small: { min_resolution: '720p', max_resolution: '1080p', reject_remux: true }
};

/** The default movie and TV rules get the chosen picture; other kinds keep theirs. */
export function tastePatches(
	profiles: QualityProfile[],
	taste: Taste
): { id: string; body: Partial<QualityProfileInput> }[] {
	return profiles
		.filter((p) => p.is_default && (p.media_kind === 'movie' || p.media_kind === 'tv'))
		.map((p) => ({ id: p.id, body: TASTE_CHANGES[taste] }));
}

/** Which preset the default movie rules match, if any. */
export function tasteOf(profiles: QualityProfile[]): Taste | undefined {
	const movie = profiles.find((p) => p.is_default && p.media_kind === 'movie');
	if (!movie) return undefined;
	return (Object.keys(TASTE_CHANGES) as Taste[]).find((t) => {
		const c = TASTE_CHANGES[t];
		return (
			c.min_resolution === movie.min_resolution &&
			c.max_resolution === movie.max_resolution &&
			c.reject_remux === movie.reject_remux
		);
	});
}
