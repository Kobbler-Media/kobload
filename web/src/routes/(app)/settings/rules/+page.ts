import { listQualityProfiles } from '#lib/api/quality.js';
import { getProtocolDefaults, getUpgradeDefaults, getVideoLength } from '#lib/api/defaults.js';
import { listIndexerHandlers } from '#lib/api/indexers.js';
import { listHandlerDefaults, listMediaTypes } from '#lib/api/media-types.js';
import { must } from '#lib/api/load.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
	const [profiles, protocol, upgrade, length, mediaTypes, handlers] = await Promise.all([
		must(listQualityProfiles()),
		must(getProtocolDefaults()),
		must(getUpgradeDefaults()),
		must(getVideoLength()),
		must(listMediaTypes()),
		must(listIndexerHandlers())
	]);
	const types = await Promise.all(
		mediaTypes.map(async (t) => ({ ...t, defaults: await must(listHandlerDefaults(t.id)) }))
	);
	return { profiles, protocol, upgrade, length, types, handlers };
};
