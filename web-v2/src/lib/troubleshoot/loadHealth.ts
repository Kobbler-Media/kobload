import { getHealth } from '#lib/api/health.js';
import type { Health } from '#lib/api/types.js';
import { sortChecks } from './health.js';

export type HealthResult = { health?: Health; error?: string };

/** A failure stays inside the card. */
export async function loadHealth(): Promise<HealthResult> {
	try {
		const h = await getHealth();
		return { health: { ...h, checks: sortChecks(h.checks) } };
	} catch (e) {
		return { error: e instanceof Error ? e.message : "Couldn't run the health check." };
	}
}
