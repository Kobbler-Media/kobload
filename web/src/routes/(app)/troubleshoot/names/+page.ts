import { listLearnedAliases } from '#lib/api/logs.js';
import { must } from '#lib/api/load.js';

export async function load() {
	return { aliases: await must(listLearnedAliases()) };
}
