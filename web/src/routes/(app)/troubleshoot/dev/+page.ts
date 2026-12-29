import { error } from '@sveltejs/kit';
import { maybe, must } from '#lib/api/load.js';
import { getDevSnapshot } from '#lib/api/tools.js';

export async function load() {
	const snapshot = await must(maybe(getDevSnapshot()));
	if (!snapshot?.dev_mode) error(404, 'Dev tools only exist when kobload runs in dev mode.');
	return { snapshot };
}
