import { API_INTERNAL_URL, ORIGIN } from '$app/env/private';

export interface ServerEnv {
	apiInternalUrl: string;
	origin: string | undefined;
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
