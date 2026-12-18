import type { Overview, UsenetStatus } from '#lib/api/types.js';

export type Speed = { bps: number; paused: boolean };

export function fromOverview(o: Overview): Speed {
	const downloads = o.active.reduce((n, d) => n + (d.speed?.live_bps ?? 0), 0);
	const streams = o.streams.reduce((n, s) => n + (s.live_bps ?? 0), 0);
	return { bps: downloads + streams, paused: !!o.paused?.paused };
}

export function fromUsenet(s: UsenetStatus): Speed {
	if (s.engine !== 'available') return { bps: 0, paused: false };
	return { bps: s.status.speed_bps ?? 0, paused: s.status.activity.kind === 'paused_low_disk' };
}

const UNITS = ['B/s', 'KB/s', 'MB/s', 'GB/s'];

export function formatRate(bps: number): string {
	let v = Math.max(0, bps);
	let i = 0;
	while (v >= 1000 && i < UNITS.length - 1) {
		v /= 1000;
		i++;
	}
	return `${v >= 100 || i === 0 ? Math.round(v) : v.toFixed(1).replace(/\.0$/, '')} ${UNITS[i]}`;
}

/** Whether a speed curve has anything to draw. */
export const hasSeries = (s: { curve: number[] }) => s.curve.some((v) => v > 0);
