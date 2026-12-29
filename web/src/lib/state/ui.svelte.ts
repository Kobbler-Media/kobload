import type { Want } from '#lib/api/wanted.js';

class Ui {
	findOpen = $state(false);
	findQuery = $state('');
	/** The want a pick is for, so Kobbler hears about it. */
	findWant = $state.raw<Want | null>(null);

	openFind(query = '', want: Want | null = null) {
		this.findQuery = query;
		this.findWant = want;
		this.findOpen = true;
	}
}

export const ui = new Ui();
