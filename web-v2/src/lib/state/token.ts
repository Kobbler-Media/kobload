// Same key as the classic web app, so one sign-in serves both.
export const TOKEN_KEY = 'kobload-token';

export function readToken(): string | null {
	try {
		return localStorage.getItem(TOKEN_KEY)?.trim() || null;
	} catch {
		return null;
	}
}

export function writeToken(token: string | null): void {
	try {
		if (token) localStorage.setItem(TOKEN_KEY, token);
		else localStorage.removeItem(TOKEN_KEY);
	} catch {
		// Private mode: the session lasts this page load.
	}
}
