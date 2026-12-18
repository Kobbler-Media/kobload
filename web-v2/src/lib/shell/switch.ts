import { savePreferences } from '#lib/api/account.js';
import { ApiError } from '#lib/api/client.js';
import type { Look, Theme } from '#lib/api/types.js';
import { lookCookie, lookToApply } from './look.js';
import { applyTheme, storedTheme } from './theme.js';

/** Remembers the choice on the server when it can (so every browser follows), then reloads into it. */
export async function switchLook(look: Look): Promise<void> {
	await savePreferences({ ui: look }).catch((e) => {
		if (!(e instanceof ApiError && e.status === 404)) throw e;
	});
	document.cookie = lookCookie(look);
	location.assign('/');
}

/** On load: follow the account's saved look and theme. True when a reload is under way. */
export function followPreferences(prefs: { ui?: Look; theme?: Theme } | undefined): boolean {
	if (prefs?.theme && prefs.theme !== storedTheme()) applyTheme(prefs.theme);
	const look = lookToApply(prefs?.ui, document.cookie);
	if (!look) return false;
	document.cookie = lookCookie(look);
	location.reload();
	return true;
}
