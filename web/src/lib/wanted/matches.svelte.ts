import { toasts } from '@koblibs/ui';
import {
	deleteMatches,
	listMatches,
	MATCHES_STREAM,
	rejectMatch,
	rejectMatches,
	type MatchEvent,
	type MatchPage,
	type WatchMatch
} from '#lib/api/wanted.js';
import { subscribe } from '#lib/state/events.svelte.js';
import { MATCH_FILTERS, type MatchFilter } from './match.js';

/** The releases found for one want, or for every want when none is given. */
export class MatchList {
	items = $state.raw<WatchMatch[]>([]);
	next = $state<string | null>(null);
	filter = $state<MatchFilter>('all');
	search = $state('');
	busy = $state(false);
	readonly #want?: string;

	constructor(first: MatchPage, want?: string) {
		this.items = first.items;
		this.next = first.next_cursor;
		this.#want = want;
	}

	#page(cursor?: string) {
		return listMatches({
			watch_pattern_id: this.#want,
			limit: 50,
			cursor,
			search: this.search.trim() || undefined,
			...MATCH_FILTERS.find((f) => f.value === this.filter)?.query
		});
	}

	async #act(fn: () => Promise<void>, fail: string) {
		this.busy = true;
		try {
			await fn();
		} catch (e) {
			toasts.error(fail, e);
		} finally {
			this.busy = false;
		}
	}

	#add(found: WatchMatch[], where: 'start' | 'end') {
		const have = new Set(this.items.map((m) => m.id));
		const fresh = found.filter((m) => !have.has(m.id));
		this.items = where === 'start' ? [...fresh, ...this.items] : [...this.items, ...fresh];
	}

	reload = () =>
		this.#act(async () => {
			const { filter, search } = this;
			const page = await this.#page();
			if (filter !== this.filter || search !== this.search) return;
			this.items = page.items;
			this.next = page.next_cursor;
		}, "Couldn't load those");

	setFilter = (f: MatchFilter) => {
		this.filter = f;
		return this.reload();
	};

	more = () =>
		this.#act(async () => {
			if (!this.next) return;
			const page = await this.#page(this.next);
			this.#add(page.items, 'end');
			this.next = page.next_cursor;
		}, "Couldn't load more");

	reject = (m: WatchMatch) =>
		this.#act(async () => {
			await rejectMatch(m.id);
			this.#markRejected([m.id]);
			toasts.show("Blocked. We won't grab that one for this.");
		}, "Couldn't turn it down");

	bulk = (what: 'reject' | 'delete', ids: string[]) =>
		this.#act(
			async () => {
				if (what === 'reject') {
					const { rejected } = await rejectMatches(ids);
					this.#markRejected(ids);
					toasts.show(`Blocked ${rejected}.`);
				} else {
					const { deleted } = await deleteMatches(ids);
					this.items = this.items.filter((m) => !ids.includes(m.id));
					toasts.show(`Deleted ${deleted} from history.`);
				}
			},
			what === 'reject' ? "Couldn't turn them down" : "Couldn't delete them"
		);

	#markRejected(ids: string[]) {
		const at = new Date().toISOString();
		this.items = this.items.map((m) =>
			ids.includes(m.id) ? { ...m, rejected: true, rejected_at: at } : m
		);
	}

	/** Shows new finds as they arrive, unless a filter or search is on. */
	follow = () =>
		subscribe(MATCHES_STREAM, (raw) => {
			const e = raw as MatchEvent;
			if (e.type !== 'created' || this.filter !== 'all' || this.search.trim()) return;
			if (this.#want) {
				if (e.watch_match.watch_pattern_id === this.#want) this.#add([e.watch_match], 'start');
				return;
			}
			// The stream doesn't say which want it is for in words; the list does.
			void this.#page()
				.then((page) => this.#add(page.items, 'start'))
				.catch(() => {});
		});
}
