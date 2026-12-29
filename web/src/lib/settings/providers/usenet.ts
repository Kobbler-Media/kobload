import type { Pill, UsenetStatus } from '#lib/api/types.js';
import type { IpPreference, UsenetServer, UsenetServerInput } from '#lib/api/usenet.js';
import { usageText, type TrafficAccount } from '#lib/troubleshoot/engine.js';

export const TLS_PORT = 563;
export const PLAIN_PORT = 119;
const GB = 1_000_000_000;
const DAY_MS = 86_400_000;
const EXPIRY_WARN_DAYS = 14;

export type UsenetDraft = {
	name: string;
	host: string;
	port: number;
	tls: boolean;
	verify_cert: boolean;
	ip_preference: IpPreference;
	connections: number;
	priority: number;
	backbone: string;
	retention_days: number | null;
	expires_on: string;
	quota_gb: number | null;
	username: string;
	password: string;
	account_connection_cap: number | null;
	enabled: boolean;
};

const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown): string => (typeof v === 'string' ? v : '');

/** A saved server, or a new one seeded from a catalogue entry's prefill and network. */
export function usenetDraft(
	server?: UsenetServer | null,
	prefill: Record<string, unknown> = {},
	name = '',
	network?: string
): UsenetDraft {
	if (server) {
		return {
			name: server.name,
			host: server.host,
			port: server.port,
			tls: server.tls,
			verify_cert: server.verify_cert,
			ip_preference: server.ip_preference,
			connections: server.connections,
			priority: server.priority,
			backbone: server.backbone ?? '',
			retention_days: server.retention_days,
			expires_on: server.expires_on ?? '',
			quota_gb: server.quota_bytes != null ? server.quota_bytes / GB : null,
			username: server.username,
			password: '',
			account_connection_cap: server.account_connection_cap,
			enabled: server.enabled
		};
	}
	const tls = typeof prefill.tls === 'boolean' ? prefill.tls : true;
	return {
		name,
		host: str(prefill.host),
		port: num(prefill.port) ?? (tls ? TLS_PORT : PLAIN_PORT),
		tls,
		verify_cert: true,
		ip_preference: 'any',
		connections: num(prefill.connections) ?? 20,
		priority: 0,
		backbone: str(prefill.backbone) || network || '',
		retention_days: num(prefill.retention_days),
		expires_on: '',
		quota_gb: null,
		username: '',
		password: '',
		account_connection_cap: num(prefill.account_connection_cap),
		enabled: true
	};
}

/** TLS on and off moves the port between the two standard ones, leaving a custom port alone. */
export function withTls(d: UsenetDraft, tls: boolean): UsenetDraft {
	const port =
		!tls && d.port === TLS_PORT ? PLAIN_PORT : tls && d.port === PLAIN_PORT ? TLS_PORT : d.port;
	return { ...d, tls, port };
}

export function usenetPayload(d: UsenetDraft): UsenetServerInput {
	return {
		name: d.name.trim(),
		host: d.host.trim(),
		port: Number(d.port),
		tls: d.tls,
		verify_cert: d.verify_cert,
		ip_preference: d.ip_preference,
		connections: Number(d.connections),
		priority: Number(d.priority ?? 0),
		backbone: d.backbone.trim() || null,
		retention_days: num(d.retention_days),
		expires_on: d.expires_on.trim() || null,
		quota_bytes: num(d.quota_gb) == null ? null : Math.round((d.quota_gb as number) * GB),
		username: d.username.trim(),
		password: d.password || null,
		account_connection_cap: num(d.account_connection_cap),
		enabled: d.enabled
	};
}

/** The saved password is only sent back to the endpoint it was typed for. */
export function endpointChanged(d: UsenetDraft, server?: UsenetServer | null): boolean {
	if (!server) return false;
	return (
		d.host.trim().toLowerCase() !== server.host.trim().toLowerCase() ||
		Number(d.port) !== server.port ||
		d.tls !== server.tls
	);
}

export function usenetProblem(d: UsenetDraft, server?: UsenetServer | null): string {
	if (!d.name.trim()) return 'Give it a name.';
	if (!d.host.trim()) return 'Type the server address.';
	if (/[\r\n]/.test(d.username) || /[\r\n]/.test(d.password))
		return "The username and password can't contain line breaks.";
	const port = Number(d.port);
	if (!Number.isInteger(port) || port < 1 || port > 65535)
		return 'The port is a number from 1 to 65535.';
	if (!Number.isInteger(Number(d.connections)) || Number(d.connections) < 1)
		return 'Use at least 1 connection.';
	if (endpointChanged(d, server) && !d.password)
		return 'Type the password again: the server, port or encryption changed.';
	return '';
}

export function expiry(expiresOn: string | null, now = new Date()): 'expired' | 'soon' | null {
	if (!expiresOn) return null;
	const today = new Date(now);
	today.setHours(0, 0, 0, 0);
	const days = (new Date(`${expiresOn}T00:00:00`).getTime() - today.getTime()) / DAY_MS;
	if (days < 0) return 'expired';
	if (days <= EXPIRY_WARN_DAYS) return 'soon';
	return null;
}

export function usenetPill(s: UsenetServer, failingHost?: string | null, now = new Date()): Pill {
	if (!s.enabled) return { label: 'Off', tone: 'neutral' };
	const ex = expiry(s.expires_on, now);
	if (ex === 'expired') return { label: 'Expired', tone: 'err' };
	if (failingHost && failingHost.toLowerCase() === s.host.toLowerCase())
		return { label: 'Failing', tone: 'err' };
	if (s.effective_connections === 0) return { label: 'Not in use', tone: 'warn' };
	if (ex === 'soon') return { label: 'Expires soon', tone: 'warn' };
	return { label: 'Working', tone: 'ok' };
}

/** The engine names a host it can't reach in its activity. */
export function failingHost(status: UsenetStatus | undefined): string | null {
	if (status?.engine !== 'available') return null;
	const a = status.status.activity;
	return a.kind === 'provider_failing' ? a.host : null;
}

/** "49 of 50 connections (SABnzbd holds the rest)", the way the old page put it. */
export function connectionsText(s: UsenetServer): string {
	if (s.effective_connections === 0)
		return `0 of ${s.connections} connections, SABnzbd uses the whole allowance`;
	if (s.effective_connections != null && s.effective_connections < s.connections)
		return `${s.effective_connections} of ${s.connections} connections, SABnzbd holds the rest`;
	return `${s.connections} connections`;
}

export function isBackup(
	s: Pick<UsenetServer, 'priority'>,
	all: Pick<UsenetServer, 'priority' | 'enabled'>[]
): boolean {
	const main = Math.min(...all.filter((x) => x.enabled).map((x) => x.priority));
	return Number.isFinite(main) && s.priority > main;
}

export function usenetSub(s: UsenetServer, all: UsenetServer[]): string {
	const parts = ['Usenet'];
	if (isBackup(s, all)) parts.push('backup for missing pieces');
	else if (s.backbone) parts.push(`${s.backbone} network`);
	parts.push(connectionsText(s));
	if (s.expires_on)
		parts.push(`${expiry(s.expires_on) === 'expired' ? 'expired' : 'expires'} ${s.expires_on}`);
	return parts.join(' · ');
}

/** Another account on the same network already has these pieces, so a new one is a backup. */
export function networkNote(
	d: Pick<UsenetDraft, 'backbone'>,
	servers: UsenetServer[],
	editingId?: string
): { note: string; backupTier: number } | null {
	const net = d.backbone.trim().toLowerCase();
	if (!net) return null;
	const same = servers.filter(
		(s) => s.id !== editingId && s.enabled && (s.backbone ?? '').toLowerCase() === net
	);
	if (!same.length) return null;
	const names = same.map((s) => s.name).join(', ');
	return {
		note: `${names} ${same.length === 1 ? 'is' : 'are'} on the ${d.backbone.trim()} network too and share its pieces, so this account only fills gaps as a backup.`,
		backupTier: Math.max(...same.map((s) => s.priority)) + 1
	};
}

export type UsenetUsage = { line: string; allowance?: { used: number; max: number } };

/** What an account moved, and for a block account how much of its allowance the engine counts as used. */
export function usenetUsage(s: UsenetServer, accounts: TrafficAccount[]): UsenetUsage | null {
	const a = accounts.find((x) => x.server_id === s.id);
	if (!a) return null;
	const line = usageText(a);
	return s.quota_bytes && a.quota_used_bytes !== undefined
		? { line, allowance: { used: a.quota_used_bytes, max: s.quota_bytes } }
		: { line };
}
