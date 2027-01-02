import { error } from '@sveltejs/kit';
import { extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export async function proxyPrivateReturnPhoto(
	fetchFn: typeof globalThis.fetch,
	returnId: string,
	photoId: string
): Promise<Response> {
	const upstreamUrl = `${getServerEnv().apiInternalUrl}/api/v1/returns/${encodeURIComponent(returnId)}/photos/${encodeURIComponent(photoId)}`;
	const upstream = await fetchFn(upstreamUrl, {
		method: 'GET'
	});

	if (!upstream.ok) {
		const ct = upstream.headers.get('content-type') ?? '';
		if (ct.includes('application/json')) {
			const payload: unknown = await upstream.json().catch(() => null);
			const parsed = extractApiError(payload, 'Evidence photo unavailable.');
			error(upstream.status || 404, parsed.message);
		}
		error(upstream.status || 404, 'Evidence photo unavailable.');
	}

	const bytes = await upstream.arrayBuffer();
	const headers = new Headers();
	headers.set('content-type', upstream.headers.get('content-type') ?? 'image/webp');
	headers.set('cache-control', 'no-store, private');
	headers.set('x-content-type-options', 'nosniff');

	return new Response(bytes, {
		status: 200,
		headers
	});
}

export async function uploadLocalReturnPhotoViaApi(
	fetchFn: typeof globalThis.fetch,
	orderId: string,
	file: File
): Promise<{ photo_id: string } | { errorStatus: number; message: string }> {
	const form = new FormData();
	form.set('order_id', orderId);
	form.set('file', file, file.name || 'evidence.jpg');

	const res = await fetchFn(`${getServerEnv().apiInternalUrl}/api/v1/returns/photos`, {
		method: 'POST',
		body: form
	});

	const payload: unknown = await res.json().catch(() => null);
	if (!res.ok) {
		const parsed = extractApiError(payload, 'Failed to upload evidence photo.');
		return { errorStatus: res.status || 400, message: parsed.message };
	}

	const photoId =
		payload &&
		typeof payload === 'object' &&
		'photo_id' in payload &&
		typeof payload.photo_id === 'string'
			? payload.photo_id
			: '';
	if (!photoId) {
		return { errorStatus: 500, message: 'Server did not return uploaded photo ID.' };
	}
	return { photo_id: photoId };
}
