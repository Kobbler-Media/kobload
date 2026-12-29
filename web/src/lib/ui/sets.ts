/** A copy of set with value added if it was missing, removed if it was there. */
export function toggled<T>(set: ReadonlySet<T>, value: T): Set<T> {
	return withEach(set, [value], !set.has(value));
}

/** A copy of set with every value added (on) or removed. */
export function withEach<T>(set: ReadonlySet<T>, values: readonly T[], on: boolean): Set<T> {
	const next = new Set(set);
	for (const v of values) {
		if (on) next.add(v);
		else next.delete(v);
	}
	return next;
}
