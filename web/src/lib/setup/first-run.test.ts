import { describe, expect, it } from 'vitest';
import { offerSetup, type Configured } from './first-run.js';

const store = () => {
	const m = new Map<string, string>();
	return {
		getItem: (k: string) => m.get(k) ?? null,
		setItem: (k: string, v: string) => void m.set(k, v)
	};
};
const none: Configured = { indexers: 0, clients: 0, debrid: 0, servers: 0 };

describe('first run', () => {
	it('offers setup once per browser when nothing is set up', () => {
		const s = store();
		expect(offerSetup(none, s)).toBe(true);
		expect(offerSetup(none, s)).toBe(false);
	});

	it.each<[string, Partial<Configured>]>([
		['a place to search', { indexers: 1 }],
		['a download app', { clients: 1 }],
		['a debrid service', { debrid: 1 }],
		['a usenet account', { servers: 1 }]
	])('leaves Home alone once there is %s', (_, c) => {
		const s = store();
		expect(offerSetup({ ...none, ...c }, s)).toBe(false);
		expect(offerSetup(none, s)).toBe(true);
	});

	it("doesn't offer it when the server couldn't say", () =>
		expect(offerSetup(undefined, store())).toBe(false));
});
