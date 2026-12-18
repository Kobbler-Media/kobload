import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
	ApiError,
	NetworkError,
	isUnreachable,
	request,
	setUnauthorizedHandler,
	withQuery
} from './client.js';
import { TOKEN_KEY } from '#lib/state/token.js';

const store = new Map<string, string>();
beforeEach(() => {
	store.clear();
	vi.stubGlobal('localStorage', {
		getItem: (k: string) => store.get(k) ?? null,
		setItem: (k: string, v: string) => store.set(k, v),
		removeItem: (k: string) => store.delete(k)
	});
});
afterEach(() => {
	vi.unstubAllGlobals();
	setUnauthorizedHandler(null);
});

function answer(status: number, body = '') {
	const seen: RequestInit[] = [];
	vi.stubGlobal('fetch', async (_: string, init: RequestInit) => {
		seen.push(init);
		return new Response(body || null, { status });
	});
	return seen;
}

describe('request', () => {
	it('sends the stored token as a bearer', async () => {
		store.set(TOKEN_KEY, 'abc');
		const seen = answer(200, '{"ok":true}');
		expect(await request('/api/v1/x')).toEqual({ ok: true });
		expect(new Headers(seen[0].headers).get('Authorization')).toBe('Bearer abc');
	});

	it('401 clears the token and tells the app', async () => {
		store.set(TOKEN_KEY, 'abc');
		const signedOut = vi.fn();
		setUnauthorizedHandler(signedOut);
		answer(401, 'nope');
		await expect(request('/api/v1/x')).rejects.toMatchObject({ status: 401 });
		expect(store.has(TOKEN_KEY)).toBe(false);
		expect(signedOut).toHaveBeenCalledOnce();
	});

	it.each([500, 502, 503])('%i keeps the token', async (status) => {
		store.set(TOKEN_KEY, 'abc');
		answer(status);
		await expect(request('/api/v1/x')).rejects.toBeInstanceOf(ApiError);
		expect(store.get(TOKEN_KEY)).toBe('abc');
	});

	it('a network failure is a NetworkError and keeps the token', async () => {
		store.set(TOKEN_KEY, 'abc');
		vi.stubGlobal('fetch', async () => {
			throw new TypeError('fetch failed');
		});
		await expect(request('/api/v1/x')).rejects.toBeInstanceOf(NetworkError);
		expect(store.get(TOKEN_KEY)).toBe('abc');
	});

	it('reads the message out of a JSON error body', async () => {
		answer(400, '{"message":"bad name"}');
		await expect(request('/api/v1/x')).rejects.toMatchObject({ status: 400, message: 'bad name' });
	});

	it('204 is undefined', async () => {
		answer(204);
		expect(await request('/api/v1/x')).toBeUndefined();
	});
});

describe('isUnreachable', () => {
	it.each([
		[new NetworkError(), true],
		[new ApiError(502, ''), true],
		[new ApiError(503, ''), true],
		[new ApiError(504, ''), true],
		[new ApiError(500, ''), false],
		[new ApiError(401, ''), false],
		[new Error('x'), false]
	])('%s -> %s', (e, want) => {
		expect(isUnreachable(e)).toBe(want);
	});
});

describe('withQuery', () => {
	it.each([
		[undefined, '/p'],
		[{}, '/p'],
		[{ a: 1, b: '', c: undefined, d: null }, '/p?a=1'],
		[{ q: 'a b', on: true }, '/p?q=a+b&on=true']
	])('%j', (q, want) => {
		expect(withQuery('/p', q)).toBe(want);
	});
});
