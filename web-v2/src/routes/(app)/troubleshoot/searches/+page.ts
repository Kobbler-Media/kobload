import { getLogSettings } from '#lib/api/logs.js';
import { must } from '#lib/api/load.js';
import { isOutcome, isReason } from '#lib/troubleshoot/sessions.js';

export async function load({ url }) {
	const p = url.searchParams;
	const reason = p.get('reason');
	const outcome = p.get('outcome');
	return {
		logging: await must(getLogSettings()),
		initial: {
			reason: isReason(reason) ? reason : 'any',
			outcome: isOutcome(outcome) ? outcome : 'all',
			q: p.get('q') ?? '',
			want: p.get('want') ?? undefined
		}
	};
}
