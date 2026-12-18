import { error } from '@sveltejs/kit';
import { loadDownloaders, loadSources } from '#lib/settings/providers/load.js';
import { isProviderSection } from '#lib/settings/sections.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async ({ params }) => {
	if (!isProviderSection(params.section)) error(404, 'No such settings section');
	if (params.section === 'sources') return { sources: await loadSources() };
	return { downloaders: await loadDownloaders() };
};
