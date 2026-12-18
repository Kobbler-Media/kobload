import { must } from '#lib/api/load.js';
import { settingsSummary } from '#lib/api/settings.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => ({ sections: (await must(settingsSummary())).sections });
