import { isUnreachable } from '#lib/api/client.js';
import { maybe } from '#lib/api/load.js';
import { getOverview, OVERVIEW_STREAM } from '#lib/api/overview.js';
import type { Overview } from '#lib/api/types.js';
import { usenetStatus } from '#lib/api/usenet.js';
import { pauseFromOverview } from '#lib/downloads/pause.js';
import { pausing } from '#lib/downloads/pausing.svelte.js';
import { fromOverview, fromUsenet, type Speed } from '#lib/shell/speed.js';
import { subscribe } from './events.svelte.js';

const POLL_MS = 3_000;

const isOverviewEvent = (d: unknown): d is { type: 'overview'; overview: Overview } =>
	typeof d === 'object' && d !== null && (d as { type?: unknown }).type === 'overview';

/** The top bar's speed pill: /overview's stream when the API has it, else the usenet engine's status. */
class Live {
	speed = $state<Speed>({ bps: 0, paused: false });

	start(): () => void {
		let stopped = false;
		let stop = () => {};
		void (async () => {
			const overview = await maybe(getOverview()).catch(() => undefined);
			if (stopped) return;
			if (overview) {
				this.#show(overview);
				stop = subscribe(OVERVIEW_STREAM, (d) => {
					if (isOverviewEvent(d)) this.#show(d.overview);
				});
			} else {
				void pausing.refresh();
				stop = this.#pollUsenet();
			}
		})();
		return () => {
			stopped = true;
			stop();
		};
	}

	#show(o: Overview) {
		this.speed = fromOverview(o);
		pausing.state = pauseFromOverview(o.paused);
	}

	#pollUsenet(): () => void {
		let timer: ReturnType<typeof setTimeout> | undefined;
		let ctrl: AbortController | undefined;
		const tick = async () => {
			ctrl = new AbortController();
			try {
				this.speed = fromUsenet(await usenetStatus(ctrl.signal));
			} catch (e) {
				if (isUnreachable(e)) this.speed = { bps: 0, paused: false };
			}
			if (!ctrl.signal.aborted) timer = setTimeout(tick, POLL_MS);
		};
		const sync = () => {
			clearTimeout(timer);
			ctrl?.abort();
			if (document.visibilityState === 'visible') void tick();
		};
		document.addEventListener('visibilitychange', sync);
		sync();
		return () => {
			document.removeEventListener('visibilitychange', sync);
			clearTimeout(timer);
			ctrl?.abort();
		};
	}
}

export const live = new Live();
