import { must } from '#lib/api/load.js';
import { getStreamPlay } from '#lib/api/streams.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ params }) => ({
	play: await must(getStreamPlay(params.id))
});
