import { describe, expect, it } from 'vitest';
import { testTicks } from './koblem.js';

describe('testTicks', () => {
	it('reached and ready', () =>
		expect(testTicks({ success: true, message: 'ok', llama_server: true })).toEqual([
			{ state: 'ok', title: 'Reached koblem', body: 'ok' },
			{ state: 'ok', title: 'Language model ready', body: undefined }
		]));
	it('reached, model down', () =>
		expect(testTicks({ success: true, message: '', llama_server: false })[1].state).toBe('warn'));
	it('unreachable says why and nothing more', () =>
		expect(testTicks({ success: false, message: 'connection refused' })).toEqual([
			{ state: 'err', title: "Couldn't reach koblem", body: 'connection refused' }
		]));
});
