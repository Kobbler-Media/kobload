import { redirect } from '@sveltejs/kit';
import { must } from '#lib/api/load.js';
import { getOverview } from '#lib/api/overview.js';
import { configured, offerSetup, setupOffered } from '#lib/setup/first-run.js';
import { link } from '#lib/shell/link.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
	if (!setupOffered() && offerSetup(await configured())) redirect(307, link('/setup'));
	return { overview: await must(getOverview()) };
};
