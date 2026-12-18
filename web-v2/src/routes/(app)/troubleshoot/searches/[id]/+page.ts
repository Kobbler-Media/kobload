import { getSession, listLearnedAliases } from '#lib/api/logs.js';
import { maybe, must } from '#lib/api/load.js';

export async function load({ params }) {
	const [session, aliases] = await Promise.all([
		must(getSession(params.id)),
		maybe(listLearnedAliases()).catch(() => undefined)
	]);
	return { session, learned: (aliases ?? []).map((a) => a.alias.toLowerCase()) };
}
