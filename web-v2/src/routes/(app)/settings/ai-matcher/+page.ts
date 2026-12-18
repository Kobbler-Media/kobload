import { getKoblemSettings } from '#lib/api/koblem.js';
import { must } from '#lib/api/load.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => ({ settings: await must(getKoblemSettings()) });
