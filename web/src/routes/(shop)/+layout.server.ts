import type { LayoutServerLoad } from './$types';
import { createApiClient } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: LayoutServerLoad = async ({ fetch }) => {
	try {
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { data, response } = await client.GET('/api/v1/categories');
		if (!response.ok || !data) {
			return { categories: [] };
		}
		return { categories: data.categories };
	} catch {
		return { categories: [] };
	}
};
