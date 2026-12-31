import type { StreamGroups, StreamSource, StreamSources } from '#lib/api/stream-sources.js';

/** Where a source can go: a group by its place, one of its own after the last, or off. */
export type Place = number | 'off';

export const groupTitle = (at: number) =>
	at === 0 ? 'Ask first' : at === 1 ? 'If nothing found' : 'If still nothing';

/** The places as a menu lists them: the same title twice would not say which is which. */
export function places(sources: StreamSources): { place: Place; label: string }[] {
	const groups = [...sources.groups, null].map((group, at) => {
		const names = group?.map((s) => s.name) ?? [];
		const which = names.length > 2 ? `${names[0]} + ${names.length - 1}` : names.join(', ');
		return { place: at, label: group ? `${groupTitle(at)}: ${which}` : 'A new group after these' };
	});
	return [...groups, { place: 'off', label: 'Off' }];
}

export const placeOf = (sources: StreamSources, source: string): Place => {
	const at = sources.groups.findIndex((g) => g.some((s) => s.source === source));
	return at < 0 ? 'off' : at;
};

export function moveTo(sources: StreamSources, source: string, to: Place): StreamSources {
	const from = placeOf(sources, source);
	const moved = [...sources.groups.flat(), ...sources.off].find((s) => s.source === source);
	if (!moved || moved.idle === 'not_for_streams' || from === to) return sources;
	const without = (list: StreamSource[]) => list.filter((s) => s !== moved);
	const groups = [...sources.groups.map(without), []].map((group, at) =>
		at === to ? [...group, moved] : group
	);
	return {
		groups: groups.filter((group) => group.length),
		off: to === 'off' ? [...without(sources.off), moved] : without(sources.off)
	};
}

export const toSave = ({ groups, off }: StreamSources): StreamGroups => ({
	groups: groups.map((group) => group.map((s) => s.source)),
	off: off.filter((s) => s.idle !== 'not_for_streams').map((s) => s.source)
});

/** What usenet finds keeps nobody from being asked, which its group's place would suggest. */
export const usenetNote = (sources: StreamSources, at: number) =>
	at < sources.groups.length - 1 && sources.groups[at].some((s) => s.source === 'usenet');
