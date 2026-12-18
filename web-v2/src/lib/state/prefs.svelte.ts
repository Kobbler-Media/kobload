import { savePreferences } from '#lib/api/account.js';
import type { Theme } from '#lib/api/types.js';
import { applyTheme, storedTheme } from '#lib/shell/theme.js';

class Prefs {
	theme = $state<Theme>(storedTheme());

	/** Applies at once; saved to the account when the server supports it. */
	async setTheme(theme: Theme) {
		this.theme = theme;
		applyTheme(theme);
		await savePreferences({ theme }).catch(() => {});
	}
}

export const prefs = new Prefs();
