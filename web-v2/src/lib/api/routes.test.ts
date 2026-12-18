// Every API wrapper must hit a route the backend registers, with the right
// method. Routes are read from the Rust router source so this fails as soon as
// either side drifts.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { afterAll, describe, expect, it, vi } from 'vitest';

const API_SRC = join(import.meta.dirname, '../../../../api/src');

// Endpoints from redesign/kobload/api-contract.md that the API agents haven't
// registered yet. Wrappers may call these; delete an entry once its route lands
// (the last test below fails until you do).
const PENDING: string[] = [];

interface Route {
	method: string;
	path: string;
	re: RegExp;
}

function rustFiles(dir: string): string[] {
	return readdirSync(dir).flatMap((n) => {
		const p = join(dir, n);
		return statSync(p).isDirectory() ? rustFiles(p) : n.endsWith('.rs') ? [p] : [];
	});
}

const pattern = (path: string) =>
	new RegExp('^' + path.replace(/\{\*[^}]+\}/g, '.*').replace(/\{[^}]+\}/g, '[^/]+') + '$');
const template = (path: string) => path.replace(/\{[^}]+\}/g, '{}');

function loadRoutes(): Route[] {
	const routes: Route[] = [];
	for (const src of rustFiles(API_SRC).map((f) => readFileSync(f, 'utf8'))) {
		let at = 0;
		while ((at = src.indexOf('.route(', at)) !== -1) {
			let depth = 0;
			let end = at + 6;
			for (; end < src.length; end++) {
				if (src[end] === '(') depth++;
				else if (src[end] === ')' && --depth === 0) break;
			}
			const body = src.slice(at + 7, end);
			at = end;
			const path = body.match(/^\s*"([^"]+)"/)?.[1];
			if (!path) continue;
			for (const m of body.matchAll(/(?:^|[.:\s(])(get|post|put|patch|delete)\(/g)) {
				routes.push({ method: m[1].toUpperCase(), path, re: pattern(path) });
			}
		}
	}
	return routes;
}

const routes = loadRoutes();
const pending = PENDING.map((p) => {
	const [method, path] = p.split(' ');
	return { method, path, re: pattern(path) };
});

const calls: { fn: string; method: string; url: string }[] = [];
let current = '';

vi.stubGlobal('fetch', async (url: string, init?: RequestInit) => {
	calls.push({ fn: current, method: (init?.method ?? 'GET').toUpperCase(), url: String(url) });
	return new Response('{}', { status: 200, headers: { 'content-type': 'application/json' } });
});
vi.stubGlobal('localStorage', { getItem: () => 'token', setItem() {}, removeItem() {} });

const modules = import.meta.glob([
	'./*.ts',
	'!./*.test.ts',
	'!./client.ts',
	'!./load.ts',
	'!./types.ts'
]);

const known = (method: string, url: string) => {
	const path = url.split('?')[0];
	return [...routes, ...pending].some((r) => r.method === method && r.re.test(path));
};

describe('API wrappers match backend routes', () => {
	it('parses a sane number of routes', () => {
		expect(routes.length).toBeGreaterThan(100);
	});

	it('every wrapper calls a registered (or pending) method + path', async () => {
		const bad: string[] = [];
		for (const [file, load] of Object.entries(modules)) {
			const mod = (await load()) as Record<string, unknown>;
			for (const [name, fn] of Object.entries(mod)) {
				if (typeof fn !== 'function' || /^[A-Z]/.test(name)) continue;
				current = `${file}:${name}`;
				const before = calls.length;
				const args = Array.from({ length: Math.max(fn.length, 1) }, (_, i) =>
					i === 0 ? 'id1' : undefined
				);
				let ret: unknown;
				try {
					ret = (fn as (...a: unknown[]) => unknown)(...args);
					if (ret instanceof Promise) ret = await ret.catch(() => undefined);
				} catch {
					continue;
				}
				for (const c of calls.slice(before)) {
					if (c.url.startsWith('/api') && !known(c.method, c.url))
						bad.push(`${current} ${c.method} ${c.url}`);
				}
				if (typeof ret === 'string' && ret.startsWith('/api') && !known('GET', ret))
					bad.push(`${current} (url) GET ${ret}`);
			}
			for (const [name, value] of Object.entries(mod)) {
				if (typeof value === 'string' && value.startsWith('/api') && !known('GET', value))
					bad.push(`${file}:${name} (stream) GET ${value}`);
			}
		}
		expect(calls.length).toBeGreaterThan(20);
		expect(bad).toEqual([]);
	});

	it('pending endpoints are not registered yet (delete the ones that are)', () => {
		const landed = pending
			.filter((p) =>
				routes.some((r) => r.method === p.method && template(r.path) === template(p.path))
			)
			.map((p) => `${p.method} ${p.path}`);
		expect(landed).toEqual([]);
	});
});

afterAll(() => vi.unstubAllGlobals());
