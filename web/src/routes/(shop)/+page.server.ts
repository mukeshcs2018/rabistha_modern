import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, fetch, url }) => {
	const { categories } = await parent();
	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });

	const [featuredRes, newestRes] = await Promise.all([
		client.GET('/api/v1/products', {
			params: { query: { featured: true, limit: 8, sort: 'featured' } }
		}),
		client.GET('/api/v1/products', {
			params: { query: { limit: 8, sort: 'newest' } }
		})
	]);

	const loadError =
		!featuredRes.response.ok && !newestRes.response.ok
			? extractApiError(featuredRes.error, 'Storefront catalog is temporarily unavailable.').message
			: null;

	return {
		categories,
		featuredProducts: featuredRes.data?.products ?? [],
		newestProducts: newestRes.data?.products ?? [],
		canonicalUrl: `${url.origin}/`,
		loadError
	};
};
