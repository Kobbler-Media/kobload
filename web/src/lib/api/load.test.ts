import { describe, expect, it } from 'vitest';
import { isHttpError } from '@sveltejs/kit';
import { ApiError, NetworkError } from './client.js';
import { maybe, must } from './load.js';

describe('must', () => {
	it('passes data through', async () => {
		expect(await must(Promise.resolve(3))).toBe(3);
	});
	it.each([404, 500, 403, 401])(
		'turns ApiError %i into a kit error with that status',
		async (s) => {
			const e = await must(Promise.reject(new ApiError(s, 'boom'))).catch((x) => x);
			expect(isHttpError(e) && e.status).toBe(s);
		}
	);
	it('turns network failures into 503', async () => {
		const e = await must(Promise.reject(new NetworkError())).catch((x) => x);
		expect(isHttpError(e) && e.status).toBe(503);
	});
});

describe('maybe', () => {
	it('404 is undefined', async () => {
		expect(await maybe(Promise.reject(new ApiError(404, 'x')))).toBeUndefined();
	});
	it.each([new ApiError(500, 'x'), new ApiError(401, 'x'), new NetworkError()])(
		'%s still throws',
		async (err) => {
			await expect(maybe(Promise.reject(err))).rejects.toBe(err);
		}
	);
});
