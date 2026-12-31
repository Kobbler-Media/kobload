import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { onCount, type HubRow } from './hub.js';
import { HUB_INDEX, hubHref, searchHub } from './hub-search.js';
import { SETTINGS_SECTIONS } from './sections.js';

describe('hub', () => {
	it('counts what is on', () => {
		const row = (label?: string): HubRow => ({
			id: label ?? 'x',
			href: '',
			title: '',
			sub: '',
			pill: label ? { label, tone: 'ok' } : undefined
		});
		expect(onCount([row('Working'), row('Off'), row('Failing'), row()])).toBe('2 of 3 on.');
		expect(onCount([row()])).toBe('');
	});
});

describe('settings search', () => {
	it.each<[string, string]>([
		['indexers', 'places'],
		['real-debrid', 'debrid'],
		['backbone', 'backbone'],
		['delete after import', 'delete-after-import'],
		['hash', 'hash-index'],
		['torrentio', 'stream-sources']
	])('"%s" finds %s first', (q, id) => expect(searchHub(q, 5)[0]?.id).toBe(id));

	it('links to the card on its section page', () => {
		expect(hubHref(searchHub('hash', 1)[0])).toBe('/settings/downloaders#hash-index');
		expect(searchHub('zzz', 5)).toEqual([]);
	});

	const APP = join(import.meta.dirname, '../../routes/(app)');
	const resolves = (href: string) => {
		const path = href.split(/[?#]/)[0];
		const dynamic = path.match(/^\/settings\/(sources|downloaders)$/);
		return existsSync(join(APP, dynamic ? 'settings/[section]' : path, '+page.svelte'));
	};

	it.each(HUB_INDEX.map((h) => [h.id, hubHref(h)]))('%s opens a page that exists (%s)', (_, href) =>
		expect(resolves(href)).toBe(true)
	);

	it.each(Object.keys(SETTINGS_SECTIONS))('finds the %s page', (section) =>
		expect(HUB_INDEX.some((h) => h.section === section && !h.href && !h.anchor)).toBe(true)
	);
});
