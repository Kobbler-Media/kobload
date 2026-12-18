import { formatAge } from '@koblibs/ui';
import type { ApiKey } from '#lib/api/keys.js';
import type { Webhook } from '#lib/api/webhooks.js';

export function keyTail(last4: string | null | undefined): string {
	return last4 ? `…${last4}` : '';
}

export function keySub(k: ApiKey): string {
	const used = k.last_used_at ? `used ${formatAge(k.last_used_at)}` : 'never used';
	return [keyTail(k.last4), k.revoked ? 'revoked' : used].filter(Boolean).join(' · ');
}

/** Live keys first, newest first; revoked ones after. */
export function sortKeys(keys: ApiKey[]): ApiKey[] {
	return [...keys].sort(
		(a, b) => Number(a.revoked) - Number(b.revoked) || b.created_at.localeCompare(a.created_at)
	);
}

/** The key Kobbler most likely uses: a live one named after it, most recently used. */
export function kobblerKey(keys: ApiKey[]): ApiKey | undefined {
	return keys
		.filter((k) => !k.revoked && /kobbler/i.test(k.name))
		.sort((a, b) => (b.last_used_at ?? '').localeCompare(a.last_used_at ?? ''))[0];
}

export const EVENT_LABELS: Record<string, string> = {
	'download.created': 'Added',
	'download.started': 'Started',
	'download.completed': 'Finished',
	'download.failed': 'Failed',
	'download.cancelled': 'Cancelled'
};

export function eventsLabel(events: string[]): string {
	if (events.length === 0) return 'Every download event';
	return events.map((e) => EVENT_LABELS[e] ?? e).join(', ');
}

export function webhookSub(w: Webhook): string {
	return eventsLabel(w.events);
}

/** Address without the scheme, as people say it. */
export function shortUrl(url: string): string {
	return url.replace(/^https?:\/\//, '').replace(/\/$/, '');
}
