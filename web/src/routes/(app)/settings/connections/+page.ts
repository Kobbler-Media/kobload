import { listApiKeys } from '#lib/api/keys.js';
import { must, maybe } from '#lib/api/load.js';
import { natsInfo } from '#lib/api/nats.js';
import { settingsSummary } from '#lib/api/settings.js';
import { listUsers } from '#lib/api/users.js';
import { listWebhooks } from '#lib/api/webhooks.js';
import type { PageLoad } from './$types';

export const load: PageLoad = async () => {
	const [keys, hooks, users, summary, nats] = await Promise.all([
		must(listApiKeys()),
		must(listWebhooks()),
		must(listUsers()),
		maybe(settingsSummary()),
		maybe(natsInfo())
	]);
	const kobbler = summary?.sections
		.find((s) => s.id === 'connections')
		?.rows.find((r) => r.id === 'kobbler');
	return { keys, hooks, users, kobbler, nats };
};
