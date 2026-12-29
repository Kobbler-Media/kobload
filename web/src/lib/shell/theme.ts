import type { Theme } from '#lib/api/types.js';

export const THEME_KEY = 'kobload-theme';

export function storedTheme(): Theme {
	try {
		return localStorage.getItem(THEME_KEY) === 'light' ? 'light' : 'dark';
	} catch {
		return 'dark';
	}
}

/** The theme saved on the account wins over this browser's. */
export function followTheme(saved: Theme | undefined): void {
	if (saved && saved !== storedTheme()) applyTheme(saved);
}

export function applyTheme(theme: Theme): void {
	document.documentElement.dataset.theme = theme;
	try {
		localStorage.setItem(THEME_KEY, theme);
	} catch {
		// Private mode: the theme lasts this page load.
	}
}
