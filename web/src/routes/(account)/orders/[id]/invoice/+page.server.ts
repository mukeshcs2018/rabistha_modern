import { error, redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, params, fetch }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, `/login?next=/orders/${params.id}/invoice`);
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data,
		error: apiError,
		response
	} = await client.GET('/api/v1/orders/{id}', {
		params: { path: { id: params.id } }
	});

	if (response.status === 404) {
		error(404, 'Order not found.');
	}

	if (!response.ok || !data) {
		const parsed = extractApiError(apiError, 'Unable to load tax invoice.');
		error(response.status || 500, parsed.message);
	}

	return {
		order: data.order
	};
};
