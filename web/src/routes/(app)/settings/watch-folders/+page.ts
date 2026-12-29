import { listWatchFolders } from '#lib/api/watch-folders.js';
import { must } from '#lib/api/load.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => ({ folders: await must(listWatchFolders()) });
