import { tick, untrack } from 'svelte';
import { goto } from '$app/navigation';
import { page } from '$app/state';
import { advanced, flash } from '@koblibs/ui';
import { currentPath } from '#lib/shell/link.js';

/** Opening a settings page at #timing, ?find=timing or ?id=people scrolls to that card and
 *  flashes it, turning Advanced on first when the card only shows there. */
export function useFind(advancedIds: string[] = ['timing', 'media-types']) {
	$effect(() => {
		const q = page.url.searchParams;
		const id = q.get('find') || page.url.hash.slice(1) || q.get('id');
		if (!id) return;
		if (advancedIds.includes(id) && !advanced.on) advanced.set(true);
		let stop: (() => void) | undefined;
		void tick().then(() => {
			const el = document.getElementById(`section-${id}`);
			if (el) stop = flash(el);
		});
		return () => stop?.();
	});
}

/** ?id=<item> (the hub's and /settings/summary's links) opens that item's editor. Only a URL
 *  change opens it, not a reload of the list after a save. */
export function openFromQuery<T extends { id: string }>(items: () => T[], open: (item: T) => void) {
	$effect(() => {
		const id = page.url.searchParams.get('id');
		if (!id) return;
		untrack(() => {
			const item = items().find((x) => x.id === id);
			if (item) open(item);
		});
	});
}

/** Drops ?id= once its editor closes, so going back or reloading doesn't open it again. */
export async function clearQuery() {
	if (page.url.searchParams.has('id')) await goto(currentPath(), { replace: true, reset: false });
}
