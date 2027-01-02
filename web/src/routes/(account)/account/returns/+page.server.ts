import { redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, fetch }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, '/login?next=/account/returns');
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const [returnsRes, settingsRes] = await Promise.all([
		client.GET('/api/v1/returns'),
		client.GET('/api/v1/returns/settings')
	]);

	const loadError =
		!returnsRes.response.ok || !returnsRes.data
			? extractApiError(returnsRes.error, 'Unable to load your return requests.').message
			: null;

	return {
		returns: returnsRes.data?.items ?? [],
		settings: settingsRes.data?.settings ?? null,
		loadError
	};
};
