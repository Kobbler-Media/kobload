import type { Tone } from '@koblibs/ui';
import type { SessionListItem } from '#lib/api/logs.js';

export const REASONS = [
	{ value: 'any', label: 'Any reason' },
	{ value: 'kobbler', label: 'Kobbler asked' },
	{ value: 'scheduled', label: 'Scheduled' },
	{ value: 'you', label: 'You searched' },
	{ value: 'feeds', label: 'New from sites' },
	{ value: 'streams', label: 'Streaming' },
	{ value: 'tests', label: 'Tests' }
] as const;
export type Reason = (typeof REASONS)[number]['value'];

const TRIGGERS: Record<Exclude<Reason, 'any'>, string[]> = {
	kobbler: ['want'],
	scheduled: ['backlog_search'],
	you: ['immediate_search', 'manual'],
	feeds: ['feed_sync'],
	streams: ['debrid_search'],
	tests: ['test']
};

export const isReason = (s: string | null): s is Reason => REASONS.some((r) => r.value === s);

/** The trigger_type filter for a reason; every known type for "any" so Clear can name them. */
export function triggersFor(reason: Reason): string[] {
	return reason === 'any' ? Object.values(TRIGGERS).flat() : TRIGGERS[reason];
}

export const OUTCOMES = [
	{ value: 'all', label: 'Every search' },
	{ value: 'grabbed', label: 'Grabbed' },
	{ value: 'nothing', label: 'Nothing good' },
	{ value: 'errors', label: 'Errors' }
] as const;
export type OutcomeFilter = (typeof OUTCOMES)[number]['value'];

export const isOutcome = (s: string | null): s is OutcomeFilter =>
	OUTCOMES.some((o) => o.value === s);

const OUTCOME_GROUP: Record<string, OutcomeFilter> = {
	downloaded: 'grabbed',
	callback_sent: 'grabbed',
	held: 'grabbed',
	no_match: 'nothing',
	skipped: 'nothing',
	error: 'errors'
};

export function matchesOutcome(
	s: Pick<SessionListItem, 'outcome' | 'error_message'>,
	f: OutcomeFilter
): boolean {
	if (f === 'all') return true;
	if (f === 'errors' && s.error_message) return true;
	return !!s.outcome && OUTCOME_GROUP[s.outcome] === f;
}

const TRIGGER_LABEL: Record<string, string> = {
	want: 'Kobbler',
	backlog_search: 'Scheduled',
	immediate_search: 'You searched',
	manual: 'You grabbed',
	feed_sync: 'New from sites',
	debrid_search: 'Streaming',
	test: 'Test'
};

export const triggerLabel = (t: string) => TRIGGER_LABEL[t] ?? t.replace(/_/g, ' ');

const OUTCOME_PILL: Record<string, { label: string; tone: Tone }> = {
	downloaded: { label: 'Grabbed', tone: 'ok' },
	callback_sent: { label: 'Sent to Kobbler', tone: 'ok' },
	held: { label: 'Held for you', tone: 'warn' },
	no_match: { label: 'Nothing good', tone: 'quiet' },
	skipped: { label: 'Nothing better', tone: 'quiet' },
	error: { label: 'Error', tone: 'bad' }
};

export function outcomePill(s: Pick<SessionListItem, 'outcome' | 'is_test' | 'finished_at'>): {
	label: string;
	tone: Tone;
} {
	if (s.outcome && OUTCOME_PILL[s.outcome]) return OUTCOME_PILL[s.outcome];
	if (s.is_test) return { label: 'Test', tone: 'quiet' };
	if (!s.finished_at) return { label: 'Still going', tone: 'busy' };
	return { label: s.outcome ? s.outcome.replace(/_/g, ' ') : 'Finished', tone: 'quiet' };
}

const str = (v: unknown) => (typeof v === 'string' && v.trim() ? v.trim() : undefined);

export function sessionTitle(
	s: Pick<
		SessionListItem,
		'pattern_metadata' | 'pattern_name' | 'source_name' | 'search_queries' | 'trigger_type'
	>
): string {
	const m = s.pattern_metadata ?? {};
	const title = str(m.title);
	if (title) {
		const by = str(m.author);
		return by ? `${title}, ${by}` : title;
	}
	if (str(s.pattern_name)) return s.pattern_name!;
	if (s.trigger_type === 'feed_sync' && s.source_name) return `${s.source_name} feed`;
	if (s.source_name) return s.source_name;
	return s.search_queries?.[0] ?? 'A search';
}

const plural = (n: number, one: string, many = one + 's') => `${n} ${n === 1 ? one : many}`;

export function sessionSummary(
	s: Pick<
		SessionListItem,
		'trigger_type' | 'releases_evaluated' | 'error_message' | 'search_queries'
	>
): string {
	const parts = [
		s.trigger_type === 'feed_sync'
			? plural(s.releases_evaluated, 'new release')
			: plural(s.releases_evaluated, 'release')
	];
	if (s.error_message) parts.push(s.error_message);
	else if (s.search_queries?.length)
		parts.push(`looked for ${s.search_queries.map((q) => `"${q}"`).join(', ')}`);
	return parts.join(' · ');
}

export function formatMs(ms: number | null | undefined): string {
	if (ms === null || ms === undefined) return '';
	if (ms < 1000) return `${ms} ms`;
	if (ms < 60_000) return `${(ms / 1000).toFixed(1).replace(/\.0$/, '')} s`;
	return `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`;
}

export function matchesText(s: SessionListItem, q: string): boolean {
	const needle = q.trim().toLowerCase();
	if (!needle) return true;
	return [sessionTitle(s), s.source_name, s.pattern_name, ...(s.search_queries ?? [])].some((v) =>
		v?.toLowerCase().includes(needle)
	);
}

/** What Clear all removes, said before it does. */
export function clearScope(opts: { reason: Reason; want?: string; feeds?: boolean }): string {
	if (opts.want)
		return 'This removes every logged search for this want, whatever its outcome. Other searches stay.';
	if (opts.feeds)
		return 'This removes everything sites sent us that was logged. The search log stays.';
	if (opts.reason === 'any')
		return 'This removes every logged search, whatever its reason or outcome.';
	const label = REASONS.find((r) => r.value === opts.reason)!.label;
	return `This removes every logged search started by "${label}", whatever its outcome. Other searches stay.`;
}
