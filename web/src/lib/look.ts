import { getAuthToken } from '#lib/stores/auth.svelte.js';

// Read by web/nginx.conf, which serves this app or web-v2 per browser.
export type Look = 'classic' | 'v2';
export type Theme = 'dark' | 'light';
type Preferences = { ui?: Look; theme?: Theme };

const apiBase = import.meta.env.VITE_API_BASE_URL || '';

export function lookCookie(look: Look): string {
  return `kobload_ui=${look}; path=/; max-age=31536000; samesite=lax`;
}

function cookieLook(): Look {
  return /(?:^|;\s*)kobload_ui=v2(?:;|$)/.test(document.cookie) ? 'v2' : 'classic';
}

async function preferencesCall(init?: {
  method: string;
  body: string;
}): Promise<Preferences | null> {
  const token = getAuthToken();
  if (!token) return null;
  const res = await fetch(`${apiBase}/api/v1/admin/me${init ? '/preferences' : ''}`, {
    ...init,
    headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }
  }).catch(() => null);
  // 404: an API without accounts preferences, or an API-key token; the cookie alone decides.
  if (!res?.ok) return null;
  const body = (await res.json()) as { preferences?: Preferences };
  return body.preferences ?? null;
}

export const savePreferences = (prefs: Preferences) =>
  preferencesCall({ method: 'PUT', body: JSON.stringify(prefs) });

/** On load: the account's saved look wins over this browser's cookie. Returns the saved theme, if any. */
export async function followSavedLook(): Promise<Theme | undefined> {
  const prefs = await preferencesCall();
  if (prefs?.ui && prefs.ui !== cookieLook()) {
    document.cookie = lookCookie(prefs.ui);
    location.reload();
  }
  return prefs?.theme;
}

export async function switchLook(look: Look): Promise<void> {
  await savePreferences({ ui: look });
  document.cookie = lookCookie(look);
  location.assign('/');
}
