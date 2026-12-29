const BACKOFF_MS = [1_000, 2_000, 5_000, 15_000, 30_000, 60_000];

/** EventSource can't send headers, so SSE carries the token as ?token=. */
export function streamUrl(path: string, token: string): string {
	return `${path}${path.includes('?') ? '&' : '?'}token=${encodeURIComponent(token)}`;
}

/** Delay before reconnect attempt n (0-based); the last step repeats forever. */
export function backoffMs(attempt: number): number {
	return BACKOFF_MS[Math.min(attempt, BACKOFF_MS.length - 1)];
}
