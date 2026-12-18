import { checkConnection } from '#lib/api/catalog.js';
import { ApiError } from '#lib/api/client.js';
import type { CatalogKind } from '#lib/api/types.js';
import { ticks } from '#lib/ui/tone.js';
import type { Check } from '@koblibs/ui';

type Body = {
	kind: CatalogKind;
	catalog_id?: string;
	fields: Record<string, unknown>;
	existing_id?: string;
};

/** Runs POST /connect/check as fields are filled (debounced). When the API doesn't have it yet
 *  (404), `available` turns false and the sheet falls back to the old per-kind Test call. */
export class Checker {
	items = $state<Check[]>([]);
	ok = $state<boolean | null>(null);
	busy = $state(false);
	available = $state(true);
	detected = $state<Record<string, unknown>>({});
	#timer: ReturnType<typeof setTimeout> | undefined;
	#seq = 0;

	schedule(body: Body, delay = 700) {
		clearTimeout(this.#timer);
		if (!this.available) return;
		this.#timer = setTimeout(() => void this.run(body), delay);
	}

	async run(body: Body): Promise<boolean | null> {
		if (!this.available) return null;
		const seq = ++this.#seq;
		this.busy = true;
		this.items = [{ state: 'pending', title: 'Checking…' }];
		try {
			const r = await checkConnection(body);
			if (seq !== this.#seq) return null;
			this.items = ticks(r);
			this.ok = r.ok;
			this.detected = r.detected ?? {};
			return r.ok;
		} catch (e) {
			if (seq !== this.#seq) return null;
			if (e instanceof ApiError && e.status === 404) {
				this.available = false;
				this.items = [];
				return null;
			}
			this.items = [
				{ state: 'err', title: "Couldn't check", body: e instanceof Error ? e.message : undefined }
			];
			this.ok = false;
			return false;
		} finally {
			if (seq === this.#seq) this.busy = false;
		}
	}

	/** The fallback path: show what an old Test call answered. */
	async show(test: () => Promise<Check[]>) {
		const seq = ++this.#seq;
		this.busy = true;
		this.items = [{ state: 'pending', title: 'Testing…' }];
		try {
			const items = await test();
			if (seq !== this.#seq) return;
			this.items = items;
			this.ok = items.every((i) => i.state !== 'err');
		} catch (e) {
			if (seq !== this.#seq) return;
			this.items = [
				{
					state: 'err',
					title: "That didn't work",
					body: e instanceof Error ? e.message : undefined
				}
			];
			this.ok = false;
		} finally {
			if (seq === this.#seq) this.busy = false;
		}
	}

	reset() {
		clearTimeout(this.#timer);
		this.#seq++;
		this.items = [];
		this.ok = null;
		this.busy = false;
		this.detected = {};
	}
}
