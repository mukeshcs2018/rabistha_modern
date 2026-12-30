import type { Cookies } from '@sveltejs/kit';
import { createApiClient, type AuthUser } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export interface ParsedSetCookie {
	name: string;
	value: string;
	path: string;
	httpOnly: boolean;
	secure: boolean;
	sameSite: 'lax' | 'strict' | 'none';
	maxAge: number | undefined;
}

export function parseSetCookieHeader(header: string): ParsedSetCookie | null {
	const parts = header
		.split(';')
		.map((part) => part.trim())
		.filter((part) => part.length > 0);
	const first = parts[0];
	if (!first) return null;

	const eqIdx = first.indexOf('=');
	if (eqIdx <= 0) return null;

	const name = first.slice(0, eqIdx).trim();
	const value = first.slice(eqIdx + 1).trim();

	let path = '/';
	let httpOnly = false;
	let secure = false;
	let sameSite: 'lax' | 'strict' | 'none' = 'lax';
	let maxAge: number | undefined;

	for (const attr of parts.slice(1)) {
		const attrEq = attr.indexOf('=');
		const key = (attrEq === -1 ? attr : attr.slice(0, attrEq)).trim().toLowerCase();
		const attrVal = attrEq === -1 ? '' : attr.slice(attrEq + 1).trim();

		if (key === 'path' && attrVal) {
			path = attrVal;
		} else if (key === 'httponly') {
			httpOnly = true;
		} else if (key === 'secure') {
			secure = true;
		} else if (key === 'samesite') {
			const lower = attrVal.toLowerCase();
			if (lower === 'lax' || lower === 'strict' || lower === 'none') {
				sameSite = lower;
			}
		} else if (key === 'max-age') {
			const parsed = Number.parseInt(attrVal, 10);
			if (Number.isFinite(parsed)) {
				maxAge = parsed;
			}
		}
	}

	return { name, value, path, httpOnly, secure, sameSite, maxAge };
}

export function forwardAuthCookiesFromResponse(response: Response, cookies: Cookies): void {
	const rawHeaders = response.headers.getSetCookie();
	for (const raw of rawHeaders) {
		const parsed = parseSetCookieHeader(raw);
		if (!parsed) continue;

		if (parsed.maxAge === 0 || parsed.value === '') {
			cookies.delete(parsed.name, {
				path: parsed.path,
				httpOnly: parsed.httpOnly,
				secure: parsed.secure,
				sameSite: parsed.sameSite
			});
			continue;
		}

		cookies.set(parsed.name, parsed.value, {
			path: parsed.path,
			httpOnly: parsed.httpOnly,
			secure: parsed.secure,
			sameSite: parsed.sameSite,
			...(parsed.maxAge !== undefined ? { maxAge: parsed.maxAge } : {})
		});
	}
}

export function resolveTurnstileToken(
	rawToken: FormDataEntryValue | null,
	publicSiteKey: string | undefined
): { ok: true; token: string } | { ok: false; message: string } {
	const token = typeof rawToken === 'string' ? rawToken.trim() : '';
	if (publicSiteKey && publicSiteKey.trim().length > 0) {
		if (!token) {
			return { ok: false, message: 'Please complete the human verification challenge.' };
		}
		return { ok: true, token };
	}

	return { ok: true, token: token || 'dev-bypass-token' };
}

export function sanitizeRedirectPath(
	candidate: string | null | undefined,
	fallback = '/account'
): string {
	if (!candidate) return fallback;
	const trimmed = candidate.trim();
	if (!trimmed.startsWith('/') || trimmed.startsWith('//') || trimmed.startsWith('/\\')) {
		return fallback;
	}
	return trimmed;
}

export function readFormString(data: FormData, key: string): string {
	const value = data.get(key);
	return typeof value === 'string' ? value.trim() : '';
}

export async function fetchCurrentUser(fetchFn: typeof globalThis.fetch): Promise<AuthUser | null> {
	try {
		const client = createApiClient({
			baseUrl: getServerEnv().apiInternalUrl,
			fetch: fetchFn
		});
		const { data, response } = await client.GET('/api/v1/me');
		if (!response.ok || !data?.user) {
			return null;
		}
		return data.user;
	} catch {
		return null;
	}
}
