import { goto } from '$app/navigation';
import { auth } from '#lib/state/auth.svelte.js';
import { closeAll } from '#lib/state/events.svelte.js';
import { link } from './link.js';

export async function signOut() {
	closeAll();
	await auth.logout();
	await goto(link('/login'));
}
