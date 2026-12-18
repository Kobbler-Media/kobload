import { must } from '#lib/api/load.js';
import { listDefinitions } from '#lib/api/indexers.js';

export async function load() {
	return { definitions: await must(listDefinitions()) };
}
