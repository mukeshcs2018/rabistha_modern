import { API_INTERNAL_URL, ORIGIN } from '$app/env/private';

export interface ServerEnv {
	apiInternalUrl: string;
	origin: string | undefined;
}

export function parseServerEnv(raw: Record<string, string | undefined>): ServerEnv {
	const rawApiUrl = (raw.API_INTERNAL_URL ?? 'http://127.0.0.1:8080').trim();
	const parsedApiUrl = new URL(rawApiUrl);
	if (parsedApiUrl.protocol !== 'http:' && parsedApiUrl.protocol !== 'https:') {
		throw new Error(`Invalid API_INTERNAL_URL protocol: ${parsedApiUrl.protocol}`);
	}

	const origin = raw.ORIGIN?.trim() || undefined;
	if (origin) {
		const parsedOrigin = new URL(origin);
		if (parsedOrigin.protocol !== 'http:' && parsedOrigin.protocol !== 'https:') {
			throw new Error(`Invalid ORIGIN protocol: ${parsedOrigin.protocol}`);
		}
	}

	return {
		apiInternalUrl: parsedApiUrl.origin,
		origin
	};
}

export function getServerEnv(): ServerEnv {
	return {
		apiInternalUrl: API_INTERNAL_URL,
		origin: ORIGIN
	};
}

export function isTrustedInternalApiUrl(targetUrl: string, apiInternalOrigin: string): boolean {
	try {
		return new URL(targetUrl).origin === new URL(apiInternalOrigin).origin;
	} catch {
		return false;
	}
}
