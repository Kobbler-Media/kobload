import type { Theme } from '#lib/api/types.js';

// Same key as the classic web app, so the theme carries across.
export const THEME_KEY = 'kobload-theme';

export function storedTheme(): Theme {
	try {
		return localStorage.getItem(THEME_KEY) === 'light' ? 'light' : 'dark';
	} catch {
		return 'dark';
	}
}

export function applyTheme(theme: Theme): void {
	document.documentElement.dataset.theme = theme;
	try {
		localStorage.setItem(THEME_KEY, theme);
	} catch {
		// Private mode: the theme lasts this page load.
	}
}
