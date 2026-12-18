import type { ResolvedPathname } from '$app/types';
import { link, route, withHash } from '#lib/shell/link.js';

export type AdvancedLink = { id: string; title: string; sub: string; href: ResolvedPathname };

/** The expert settings that live outside the four hub cards. */
export const advancedLinks = (): AdvancedLink[] => [
	{
		id: 'definitions',
		title: 'Site definitions',
		sub: "Recipes for torrent sites, updated from Prowlarr's list",
		href: link('/troubleshoot/definitions')
	},
	{
		id: 'media-types',
		title: 'Media types and categories',
		sub: 'Which site categories each kind searches, and usenet or torrents first per kind',
		href: withHash(link('/settings/rules'), 'media-types')
	},
	{
		id: 'timing',
		title: 'Timing',
		sub: 'How long and how often kobload keeps looking',
		href: withHash(link('/settings/rules'), 'timing')
	},
	{
		id: 'watch-folders',
		title: 'Watch folders',
		sub: 'Folders kobload checks for files you drop in yourself',
		href: link('/settings/watch-folders')
	},
	{
		id: 'ai-matcher',
		title: 'AI matcher',
		sub: 'Asks koblem when a release name is hard to read',
		href: link('/settings/ai-matcher')
	},
	{
		id: 'hash-index',
		title: 'Streaming hash index',
		sub: 'Torrents kobload can look up instantly for debrid streams',
		href: withHash(route('/settings/[section]', { section: 'downloaders' }), 'hash-index')
	},
	{
		id: 'logging',
		title: 'Logging',
		sub: 'What kobload records about searches, feeds and streams, and for how long',
		href: link('/troubleshoot')
	}
];
