import { getMe, logout as apiLogout } from '#lib/api/account.js';
import { ApiError, NetworkError } from '#lib/api/client.js';
import { reviewCount } from '#lib/api/review.js';
import type { Me } from '#lib/api/types.js';
import { classify, type SessionStatus } from './session.js';
import { readToken, writeToken } from './token.js';

/** HTTP status of a call, or null when it never got an answer. */
async function statusOf(p: Promise<unknown>): Promise<number | null> {
	try {
		await p;
		return 200;
	} catch (e) {
		if (e instanceof ApiError) return e.status;
		if (e instanceof NetworkError) return null;
		throw e;
	}
}

class Auth {
	status = $state<SessionStatus>('loading');
	/** Null until /admin/me exists on this server. */
	me = $state<Me | null>(null);
	#pending: Promise<SessionStatus> | null = null;

	get email() {
		return this.me?.email ?? '';
	}

	refresh(): Promise<SessionStatus> {
		this.#pending ??= this.#load().finally(() => (this.#pending = null));
		return this.#pending;
	}

	async #load(): Promise<SessionStatus> {
		if (!readToken()) return (this.status = 'anon');
		let me: Me | null = null;
		let status = await statusOf(getMe().then((m) => (me = m)));
		// Older APIs have no /admin/me: any authed endpoint proves the token.
		if (status === 404) status = await statusOf(reviewCount());
		const next = classify(status);
		if (next === 'anon') writeToken(null);
		this.me = next === 'authed' ? me : null;
		return (this.status = next);
	}

	async login(email: string, password: string): Promise<void> {
		let res: Response;
		try {
			res = await fetch('/api/v1/admin/login', {
				method: 'POST',
				headers: { 'Content-Type': 'application/json' },
				body: JSON.stringify({ email, password })
			});
		} catch {
			throw new Error("The server isn't answering. Try again in a moment.");
		}
		if (res.status === 401 || res.status === 400) throw new Error('Wrong email or password.');
		if (res.status === 429) throw new Error('Too many tries. Wait a minute and try again.');
		if (!res.ok) throw new Error('The server could not sign you in. Try again in a moment.');
		const { token } = (await res.json()) as { token: string };
		writeToken(token);
		await this.refresh();
	}

	async logout(): Promise<void> {
		await apiLogout().catch(() => {});
		writeToken(null);
		this.markSignedOut();
	}

	markSignedOut() {
		this.me = null;
		this.status = 'anon';
	}
}

export const auth = new Auth();
