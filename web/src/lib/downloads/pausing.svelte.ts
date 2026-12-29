import { getPause, pauseAll, resumeAll } from '#lib/api/downloads.js';
import { maybe } from '#lib/api/load.js';
import type { PauseState } from '#lib/api/types.js';
import { pauseBody, type PauseChoice } from './pause.js';

/** The global pause, shared by every pause control and the shell's pill. undefined until first read. */
class Pausing {
	state = $state<PauseState | undefined>();

	async refresh() {
		this.state = await maybe(getPause()).catch(() => this.state);
	}

	async pause(choice: PauseChoice) {
		const body = pauseBody(choice, new Date());
		await pauseAll(body);
		this.state = { paused: true, until: body.until };
		void this.refresh();
	}

	async resume() {
		await resumeAll();
		this.state = { paused: false };
		void this.refresh();
	}
}

export const pausing = new Pausing();
