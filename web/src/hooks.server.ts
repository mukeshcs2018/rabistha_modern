import type { Handle, HandleFetch } from '@sveltejs/kit/hooks';
import { getServerEnv, isTrustedInternalApiUrl } from '#lib/server/env.ts';

export const handle: Handle = async ({ event, resolve }) => {
	const response = await resolve(event);
	response.headers.set('x-content-type-options', 'nosniff');
	response.headers.set('x-frame-options', 'DENY');
	response.headers.set('referrer-policy', 'strict-origin-when-cross-origin');
	return response;
};

/**
 * Forwards session cookies, client IP, request ID, User-Agent, and Origin only to our configured localhost Rust API.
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

		const origin = event.request.headers.get('origin');
		if (origin && !headers.has('origin')) {
			headers.set('origin', origin);
		}

		const userAgent = event.request.headers.get('user-agent');
		if (userAgent && !headers.has('user-agent')) {
			headers.set('user-agent', userAgent);
		}

		const requestId = event.request.headers.get('x-request-id');
		if (requestId && !headers.has('x-request-id')) {
			headers.set('x-request-id', requestId);
		}

		return fetch(new Request(request, { headers }));
	}

	return fetch(request);
};
