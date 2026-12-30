import type { HandleFetch } from '@sveltejs/kit/hooks';
import { getServerEnv, isTrustedInternalApiUrl } from '#lib/server/env.ts';

/**
 * Forwards session cookies and client IP only to our configured localhost Rust API.
 */
export const handleFetch: HandleFetch = async ({ event, request, fetch }) => {
	const { apiInternalUrl } = getServerEnv();

	if (isTrustedInternalApiUrl(request.url, apiInternalUrl)) {
		const headers = new Headers(request.headers);
		const cookie = event.request.headers.get('cookie');
		if (cookie && !headers.has('cookie')) {
			headers.set('cookie', cookie);
		}

		const clientIp = event.request.headers.get('cf-connecting-ip') ?? event.getClientAddress();
		if (clientIp && !headers.has('cf-connecting-ip')) {
			headers.set('cf-connecting-ip', clientIp);
		}

		return fetch(new Request(request, { headers }));
	}

	return fetch(request);
};
