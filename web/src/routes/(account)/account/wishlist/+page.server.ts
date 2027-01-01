import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, fetch, setHeaders }) => {
	setHeaders({ 'cache-control': 'no-store, private' });
	const { user } = await parent();
	if (!user) {
		redirect(303, '/login?next=%2Faccount%2Fwishlist');
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, error, response } = await client.GET('/api/v1/wishlist');
	if (!response.ok || !data) {
		const parsed = extractApiError(error, 'Unable to load wishlist.');
		return {
			user,
			items: [],
			loadError: parsed.message
		};
	}

	return {
		user,
		items: data.items,
		loadError: null
	};
};

export const actions: Actions = {
	removeItem: async ({ request, fetch }) => {
		const data = await request.formData();
		const productId = readFormString(data, 'product_id');
		if (!productId) {
			return fail(400, { message: 'Missing product identifier.' });
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.DELETE('/api/v1/wishlist/{product_id}', {
			params: { path: { product_id: productId } }
		});
		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to remove saved item.');
			return fail(response.status || 400, { message: parsed.message });
		}

		return {
			successMessage: 'Removed from your wishlist.'
		};
	}
};
