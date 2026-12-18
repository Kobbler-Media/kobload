import type { Accent } from '@koblibs/ui';
import type { Kind } from '#lib/api/types.js';

/** A kind tile's accent; kinds with no area colour get a quiet tile. */
export const KIND_ACCENT: Partial<Record<Kind, Accent>> = {
	movie: 'movies',
	tv: 'tv',
	sport: 'sports',
	book: 'books',
	audiobook: 'audio',
	music: 'audio'
};

export const KIND_LABEL: Record<Kind, string> = {
	movie: 'Movie',
	tv: 'Show',
	sport: 'Sport',
	book: 'Book',
	audiobook: 'Audiobook',
	music: 'Music',
	game: 'Game',
	software: 'Software',
	other: 'Other'
};
