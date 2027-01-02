import { error, redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, params, url, fetch }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, `/login?next=/account/returns/${params.id}`);
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data,
		error: apiError,
		response
	} = await client.GET('/api/v1/returns/{id}', {
		params: { path: { id: params.id } }
	});

	if (response.status === 404) {
		error(404, 'Return request not found.');
	}

	if (!response.ok || !data) {
		const parsed = extractApiError(apiError, 'Unable to load return request details.');
		error(response.status || 500, parsed.message);
	}

	return {
		returnRequest: data.return_request,
		submitted: url.searchParams.get('submitted') === '1'
	};
};
