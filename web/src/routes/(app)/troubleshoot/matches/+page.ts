import { must } from '#lib/api/load.js';
import { listMatches } from '#lib/api/wanted.js';

export async function load() {
	return { first: await must(listMatches({ limit: 50 })) };
}
