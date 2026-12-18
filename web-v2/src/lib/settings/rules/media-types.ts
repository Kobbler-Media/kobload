import type { IndexerHandler } from '#lib/api/indexers.js';
import type { HandlerDefault, MediaType } from '#lib/api/media-types.js';
import { orderSentence } from '../rules.js';

export type MediaTypeRow = MediaType & { defaults: HandlerDefault[] };

export type TypeOrder = 'main' | 'usenet' | 'torrent';

export const TYPE_ORDER_OPTIONS: { value: TypeOrder; label: string }[] = [
	{ value: 'main', label: 'Follow the main order' },
	{ value: 'usenet', label: 'Usenet first' },
	{ value: 'torrent', label: 'Torrents first' }
];

export function typeOrderOf(priority: string[]): TypeOrder {
	return priority[0] === 'usenet' ? 'usenet' : priority[0] === 'torrent' ? 'torrent' : 'main';
}

export function typeOrderToPriority(o: TypeOrder): string[] {
	return o === 'usenet' ? ['usenet', 'torrent'] : o === 'torrent' ? ['torrent', 'usenet'] : [];
}

/** The order part of a media type PATCH. An empty delay field, or following the main order, sends null: no wait of its own. */
export function typeOrderPatch(
	o: TypeOrder,
	delay: string
): { protocol_priority: string[]; protocol_delay_minutes: number | null } {
	const protocol_priority = typeOrderToPriority(o);
	return {
		protocol_priority,
		protocol_delay_minutes: protocol_priority.length && delay !== '' ? Number(delay) : null
	};
}

type Handler = Pick<IndexerHandler, 'id' | 'name'>;

const handlerName = (handlers: Handler[], id: string) =>
	handlers.find((h) => h.id === id)?.name ?? id;

/** "Newznab 5000, 5030 · usenet first, torrents after 2h" for a media type's row. */
export function mediaTypeSummary(t: MediaTypeRow, handlers: Handler[]): string {
	const cats = t.defaults
		.filter((d) => d.category_ids.length)
		.map((d) => `${handlerName(handlers, d.handler_type)} ${d.category_ids.join(', ')}`);
	const order = t.protocol_priority.length
		? orderSentence(t.protocol_priority, t.protocol_delay_minutes).toLowerCase()
		: 'follows the main order';
	return [...cats, order].join(' · ');
}

/** Handlers whose categories changed, to save one by one. */
export function changedDefaults(
	before: HandlerDefault[],
	after: Record<string, string[]>
): { handler_type: string; category_ids: string[] }[] {
	const was = (h: string) => before.find((d) => d.handler_type === h)?.category_ids ?? [];
	return Object.entries(after)
		.filter(([h, ids]) => ids.join(',') !== was(h).join(','))
		.map(([handler_type, category_ids]) => ({ handler_type, category_ids }));
}
