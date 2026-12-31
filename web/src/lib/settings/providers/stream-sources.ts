import type { StreamSource, StreamSourceRow, When } from '#lib/api/stream-sources.js';

const HELP: Record<string, string> = {
	index: 'Public torrents kobload already knows about.',
	torrentio: 'Public torrents, and which ones Real-Debrid has ready.',
	zilean: 'Public torrents that debrid users share.',
	eztv: 'Public torrents of TV shows.',
	usenet: "All asked at once. Each one's own Order decides which gets the grab."
};

export const sourceHelp = (s: StreamSource) =>
	s.available ? (HELP[s.source] ?? 'Torrent site') : 'Turned off as an indexer, so not asked.';

export const WHEN: { value: When; label: string }[] = [
	{ value: 'always', label: 'Always' },
	{ value: 'if_nothing', label: 'If nothing found yet' },
	{ value: 'with_above', label: 'With the one above' }
];

/** The first row has nothing above it to go with. */
export const choices = (at: number) => (at === 0 ? WHEN.slice(0, 2) : WHEN);

function effective(rows: StreamSourceRow[], at: number): When {
	for (let i = at; i >= 0; i--) if (rows[i].when !== 'with_above') return rows[i].when;
	return 'if_nothing';
}

/** Moves a row without changing when any other is asked: one that went with the row above
 *  would otherwise follow whichever row ends up there. */
export function moveRow<T extends StreamSourceRow>(rows: T[], from: number, to: number): T[] {
	if (from === to || !rows[from] || !rows[to]) return rows;
	const next = [...rows];
	const settle = (at: number, when: When) => {
		if (next[at]?.when === 'with_above') next[at] = { ...next[at], when };
	};
	if (next[from].when !== 'with_above') settle(from + 1, next[from].when);
	const [moved] = next.splice(from, 1);
	if (moved.when !== 'with_above' && next[to]) settle(to, effective(next, to));
	next.splice(to, 0, moved);
	settle(0, 'if_nothing');
	return next;
}

export const toSave = (rows: StreamSource[]): StreamSourceRow[] =>
	rows.map(({ source, on, when }) => ({ source, on, when }));
