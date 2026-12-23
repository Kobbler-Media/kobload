import type { ClientInput, ClientType, DownloadClient } from '#lib/api/clients.js';
import type { Pill } from '#lib/api/types.js';

export type ClientDraft = {
	name: string;
	client_type: string;
	fields: Record<string, string>;
	is_default: boolean;
	delete_after_import: boolean;
	enabled: boolean;
};

/** Fields every type can carry; a type's own list says which it shows. */
const FIELD_KEYS = [
	'base_url',
	'api_key',
	'username',
	'password',
	'category',
	'download_dir',
	'seed_ratio',
	'seed_time_minutes'
] as const;

/** The built-in torrent engine takes public torrents by itself and deletes them once they have
 *  seeded, so being the default or not means nothing to it. */
export const TORRENT_ENGINE = 'torrent';

/** A new app is named after its type, is the default when its protocol has none, and
 *  usenet apps delete after import. */
export function typeDefaults(type: ClientType | undefined, existing: DownloadClient[]) {
	if (!type) return null;
	return {
		name: type.name,
		is_default:
			type.id !== TORRENT_ENGINE &&
			!existing.some((c) => c.protocol === type.protocol && c.is_default),
		delete_after_import: type.protocol === 'usenet' || type.id === TORRENT_ENGINE
	};
}

export function clientDraft(
	c: DownloadClient | null | undefined,
	typeId: string,
	types: ClientType[],
	existing: DownloadClient[],
	prefill: Record<string, unknown> = {}
): ClientDraft {
	if (c) {
		const fields: Record<string, string> = {};
		for (const k of FIELD_KEYS) fields[k] = c[k] == null ? '' : String(c[k]);
		return {
			name: c.name,
			client_type: c.client_type,
			fields,
			is_default: c.is_default,
			delete_after_import: c.delete_after_import,
			enabled: c.enabled
		};
	}
	const seed = typeDefaults(
		types.find((t) => t.id === typeId),
		existing
	);
	const fields: Record<string, string> = {};
	for (const k of FIELD_KEYS) fields[k] = prefill[k] == null ? '' : String(prefill[k]);
	return {
		name: seed?.name ?? '',
		client_type: typeId,
		fields,
		is_default: seed?.is_default ?? false,
		delete_after_import: seed?.delete_after_import ?? false,
		enabled: true
	};
}

/** Switching type renames an untouched name and resets the type's defaults. */
export function switchType(
	d: ClientDraft,
	typeId: string,
	types: ClientType[],
	existing: DownloadClient[]
): ClientDraft {
	const seed = typeDefaults(
		types.find((t) => t.id === typeId),
		existing
	);
	if (!seed) return { ...d, client_type: typeId };
	const untouched = !d.name || types.some((t) => t.name === d.name);
	return {
		...d,
		client_type: typeId,
		name: untouched ? seed.name : d.name,
		is_default: typeId !== TORRENT_ENGINE && (d.is_default || seed.is_default),
		delete_after_import: seed.delete_after_import
	};
}

export function missingFields(d: ClientDraft, type: ClientType | undefined): string[] {
	return (type?.fields ?? [])
		.filter((f) => f.required && !d.fields[f.name]?.trim())
		.map((f) => f.label);
}

export function clientProblem(d: ClientDraft, type: ClientType | undefined): string {
	if (!d.name.trim()) return 'Give it a name.';
	const missing = missingFields(d, type);
	return missing.length ? `Fill in ${missing.join(', ')}.` : '';
}

const text = (v: string | undefined) => v?.trim() || null;
const number = (v: string | undefined, int = false) => {
	if (!v?.trim()) return null;
	const n = int ? Number.parseInt(v, 10) : Number.parseFloat(v);
	return Number.isNaN(n) ? null : n;
};

export function clientPayload(d: ClientDraft, type: ClientType | undefined): ClientInput {
	return {
		name: d.name.trim(),
		client_type: d.client_type,
		protocol: type?.protocol ?? 'torrent',
		base_url: d.fields.base_url?.trim() ?? '',
		api_key: text(d.fields.api_key),
		username: text(d.fields.username),
		password: text(d.fields.password),
		category: text(d.fields.category),
		download_dir: text(d.fields.download_dir),
		seed_ratio: number(d.fields.seed_ratio),
		seed_time_minutes: number(d.fields.seed_time_minutes, true),
		is_default: d.is_default,
		delete_after_import: d.delete_after_import,
		enabled: d.enabled
	};
}

/** What the test call takes: the type and the type's own fields that are filled in. */
export function clientTestBody(
	d: ClientDraft,
	type: ClientType | undefined
): { client_type: string } & Record<string, unknown> {
	const body: { client_type: string } & Record<string, unknown> = { client_type: d.client_type };
	for (const f of type?.fields ?? []) if (d.fields[f.name]) body[f.name] = d.fields[f.name];
	return body;
}

export function clientPill(c: DownloadClient): Pill {
	if (!c.enabled) return { label: 'Off', tone: 'neutral' };
	return { label: c.is_default ? 'Default' : 'On', tone: 'ok' };
}

export function clientSub(c: DownloadClient, types: ClientType[]): string {
	const type = types.find((t) => t.id === c.client_type);
	const kind =
		c.protocol === 'usenet'
			? 'Usenet app'
			: c.protocol === 'torrent'
				? 'Torrent app'
				: 'Download app';
	const parts = [kind];
	if (c.client_type === 'usenet' || c.client_type === TORRENT_ENGINE) parts.push('built in');
	else if (c.base_url) parts.push(`at ${host(c.base_url)}`);
	else if (type) parts.push(type.name);
	if (c.client_type === TORRENT_ENGINE) parts.push('public torrents, removed once seeded');
	else if (c.delete_after_import) parts.push('removes files once Kobbler has them');
	return parts.join(' · ');
}

function host(url: string): string {
	try {
		return new URL(url).host;
	} catch {
		return url;
	}
}
