import type { Check } from '@koblibs/ui';
import type { KoblemTest } from '#lib/api/koblem.js';

/** The test answer as ticks: reached koblem, then whether its language model is up. */
export function testTicks(t: KoblemTest): Check[] {
	const ticks: Check[] = [
		{
			state: t.success ? 'ok' : 'err',
			title: t.success ? 'Reached koblem' : "Couldn't reach koblem",
			body: t.message || undefined
		}
	];
	if (t.success && t.llama_server !== undefined)
		ticks.push({
			state: t.llama_server ? 'ok' : 'warn',
			title: t.llama_server ? 'Language model ready' : 'Language model not running',
			body: t.llama_server ? undefined : 'koblem starts it when a search needs it.'
		});
	return ticks;
}
