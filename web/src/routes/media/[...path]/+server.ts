import { error } from '@sveltejs/kit';
import type { RequestHandler } from './$types';
import { getServerEnv } from '#lib/server/env.ts';

export const GET: RequestHandler = async ({ params, fetch, request }) => {
	const cleanPath = params.path.replace(/^\/+/, '');
	if (!cleanPath || cleanPath.includes('..') || cleanPath.includes('\\')) {
		error(400, 'Invalid media path.');
	}

	const target = `${getServerEnv().apiInternalUrl.replace(/\/+$/, '')}/media/${cleanPath}`;
	const headers = new Headers();
	const ifNoneMatch = request.headers.get('if-none-match');
	if (ifNoneMatch) {
		headers.set('if-none-match', ifNoneMatch);
	}

	const upstream = await fetch(target, { headers });
	if (upstream.status === 404) {
		error(404, 'Media file not found.');
	}

	const outHeaders = new Headers();
	for (const key of ['content-type', 'cache-control', 'etag', 'content-length']) {
		const val = upstream.headers.get(key);
		if (val) {
			outHeaders.set(key, val);
		}
	}
	outHeaders.set('x-content-type-options', 'nosniff');

	return new Response(upstream.body, {
		status: upstream.status,
		headers: outHeaders
	});
};
