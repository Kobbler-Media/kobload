import { getLogSettings } from '#lib/api/logs.js';
import { must } from '#lib/api/load.js';
import { isOutcome } from '#lib/troubleshoot/sessions.js';

export async function load({ url }) {
	const outcome = url.searchParams.get('outcome');
	return {
		logging: await must(getLogSettings()),
		initial: {
			reason: 'feeds' as const,
			outcome: isOutcome(outcome) ? outcome : 'all',
			q: url.searchParams.get('q') ?? ''
		}
	};
}
