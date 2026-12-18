import type { DebridInput, DebridProvider, DebridTestResult } from '#lib/api/debrid.js';
import type { Pill } from '#lib/api/types.js';
import type { Check } from '@koblibs/ui';

export const DEBRID_TYPES = [
	{ value: 'real_debrid', label: 'Real-Debrid' },
	{ value: 'alldebrid', label: 'AllDebrid' },
	{ value: 'premiumize', label: 'Premiumize' },
	{ value: 'torbox', label: 'TorBox' },
	{ value: 'usenet', label: 'Usenet, own engine' }
];

export const debridLabel = (type: string) =>
	DEBRID_TYPES.find((t) => t.value === type)?.label ?? type;

/** The usenet entry streams through kobload's own engine from the usenet accounts, so it has no key. */
export const needsKey = (type: string) => type !== 'usenet';

export type DebridDraft = DebridInput;

export function debridDraft(
	p?: DebridProvider | null,
	type = 'real_debrid',
	name?: string
): DebridDraft {
	return {
		name: p?.name ?? name ?? debridLabel(type),
		provider_type: p?.provider_type ?? type,
		api_key: '',
		enabled: p?.enabled ?? true,
		priority: p?.priority ?? 0
	};
}

export function debridPayload(d: DebridDraft): DebridInput {
	return {
		...d,
		name: d.name.trim(),
		api_key: needsKey(d.provider_type) ? d.api_key.trim() : '',
		priority: Number(d.priority) || 0
	};
}

export function debridProblem(d: DebridDraft): string {
	if (!d.name.trim()) return 'Give it a name.';
	if (needsKey(d.provider_type) && !d.api_key.trim()) return 'Paste the API token.';
	return '';
}

export const lastFour = (last4: string | null) => (last4 ? `ending ${last4}` : '');

const dateOnly = (iso: string) =>
	new Date(iso).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });

export function debridPill(p: DebridProvider, now = Date.now()): Pill {
	if (!p.enabled) return { label: 'Off', tone: 'neutral' };
	if (!needsKey(p.provider_type)) return { label: 'Working', tone: 'ok' };
	const a = p.account;
	if (a?.error) return { label: "Can't sign in", tone: 'err' };
	if (a?.expires_at && Date.parse(a.expires_at) < now) return { label: 'Expired', tone: 'err' };
	if (a?.premium === false) return { label: 'Not premium', tone: 'warn' };
	if (a?.expires_at && Date.parse(a.expires_at) - now < 14 * 86_400_000)
		return { label: 'Expires soon', tone: 'warn' };
	return { label: 'Working', tone: 'ok' };
}

export function debridSub(p: DebridProvider): string {
	if (!needsKey(p.provider_type))
		return 'Streams usenet releases through the built-in engine and your usenet accounts';
	const parts = ['Debrid'];
	const a = p.account;
	if (a?.premium) parts.push(a.expires_at ? `premium until ${dateOnly(a.expires_at)}` : 'premium');
	else if (a?.premium === false) parts.push('free account');
	parts.push(`order ${p.priority}`);
	return parts.join(' · ');
}

/** The old test's account details as ticks. */
export function debridTicks(r: DebridTestResult): Check[] {
	const out: Check[] = [
		{
			state: r.success ? 'ok' : 'err',
			title: r.success ? 'Signed in' : "Couldn't sign in",
			body: r.message
		}
	];
	const a = r.account;
	if (!a) return out;
	if (a.username) out.push({ state: 'ok', title: `Account ${a.username}` });
	if (a.premium != null)
		out.push({
			state: a.premium ? 'ok' : 'warn',
			title: a.premium ? 'Premium account' : 'Not a premium account',
			body: a.expiration ? `Paid up until ${a.expiration}` : undefined
		});
	if (a.remaining_traffic) out.push({ state: 'ok', title: `${a.remaining_traffic} left` });
	return out;
}
