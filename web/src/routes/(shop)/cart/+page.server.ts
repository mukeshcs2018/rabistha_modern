import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { forwardAuthCookiesFromResponse, readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { checkShippingQuoteAction } from '#lib/server/shipping.ts';

export const load: PageServerLoad = async ({ fetch, setHeaders }) => {
	setHeaders({ 'cache-control': 'no-store, private' });
	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });

	try {
		const { data, error, response } = await client.GET('/api/v1/cart');
		if (!response.ok || !data) {
			const parsed = extractApiError(error, 'Unable to load your shopping bag.');
			return {
				cart: null,
				taxPreview: null,
				taxError: null,
				loadError: parsed.message
			};
		}

		let taxPreview = null;
		let taxError: string | null = null;
		if (data.cart.items.length > 0) {
			const {
				data: previewData,
				error: previewApiError,
				response: previewRes
			} = await client.POST('/api/v1/tax/preview', { body: {} });
			if (previewRes.ok && previewData) {
				taxPreview = previewData;
			} else if (!previewRes.ok) {
				taxError = extractApiError(previewApiError, 'Unable to preview GST breakdown.').message;
			}
		}

		return {
			cart: data.cart,
			taxPreview,
			taxError,
			loadError: null
		};
	} catch {
		return {
			cart: null,
			taxPreview: null,
			taxError: null,
			loadError: 'Unable to reach the Rabistha bag service.'
		};
	}
};

export const actions: Actions = {
	updateQuantity: async ({ request, fetch }) => {
		const data = await request.formData();
		const id = readFormString(data, 'item_id');
		const quantity = Number.parseInt(readFormString(data, 'quantity'), 10);

		if (!id || !Number.isFinite(quantity) || quantity < 1) {
			return fail(400, {
				message: 'Quantity must be at least 1.',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.PATCH('/api/v1/cart/items/{id}', {
			params: { path: { id } },
			body: { quantity, measurements: null, custom_note: null }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to update item quantity.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: 'Shopping bag updated.'
		};
	},

	removeItem: async ({ request, fetch }) => {
		const data = await request.formData();
		const id = readFormString(data, 'item_id');
		if (!id) {
			return fail(400, { message: 'Missing item identifier.', fields: null });
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.DELETE('/api/v1/cart/items/{id}', {
			params: { path: { id } }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to remove item.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: 'Item removed from bag.'
		};
	},

	clearCart: async ({ fetch, cookies }) => {
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.DELETE('/api/v1/cart');
		forwardAuthCookiesFromResponse(response, cookies);

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to clear your bag.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: 'Shopping bag cleared.'
		};
	},
	checkShipping: async ({ request, fetch }) => checkShippingQuoteAction(request, fetch)
};
