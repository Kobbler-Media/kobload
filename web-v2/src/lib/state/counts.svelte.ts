import { reviewCount } from '#lib/api/review.js';

const POLL_MS = 60_000;

/** The Wanted nav badge: review items that could use a look. */
class Counts {
	wanted = $state(0);

	async refresh() {
		try {
			this.wanted = (await reviewCount()).open;
		} catch {
			// Keep the last count; the shell shows connection trouble elsewhere.
		}
	}

	start(): () => void {
		void this.refresh();
		const t = setInterval(
			() => document.visibilityState === 'visible' && void this.refresh(),
			POLL_MS
		);
		return () => clearInterval(t);
	}
}

export const counts = new Counts();
