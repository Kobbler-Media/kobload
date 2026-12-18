export type SessionStatus = 'loading' | 'authed' | 'anon' | 'unreachable';

/** Maps a probe of an authed endpoint to a session state. `null` is a network
 *  failure. Only a 401 means signed out: a proxy in front of a stopped API
 *  answers 502/503/504, and that must never sign anyone out. */
export function classify(status: number | null): Exclude<SessionStatus, 'loading'> {
	if (status !== null && status >= 200 && status < 300) return 'authed';
	if (status === 401) return 'anon';
	return 'unreachable';
}
