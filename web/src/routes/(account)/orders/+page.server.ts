import { redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, url, fetch }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, '/login?next=/orders');
	}

	const cursor = url.searchParams.get('cursor')?.trim() || undefined;
	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, error, response } = await client.GET('/api/v1/orders', {
		params: {
			query: {
				...(cursor ? { cursor } : {}),
				limit: 20
			}
		}
	});

	if (!response.ok || !data) {
		const parsed = extractApiError(error, 'Unable to load your orders.');
		return {
			orders: [],
			nextCursor: null,
			loadError: parsed.message
		};
	}

	return {
		orders: data.items,
		nextCursor: data.next_cursor ?? null,
		loadError: null
	};
};
