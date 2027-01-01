import { error, fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, params, url, fetch }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, `/login?next=/orders/${params.id}`);
	}

	const paymentState = url.searchParams.get('payment')?.trim() || null;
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
		const parsed = extractApiError(apiError, 'Unable to load order details.');
		error(response.status || 500, parsed.message);
	}

	return {
		order: data.order,
		paymentState
	};
};

export const actions: Actions = {
	cancelPending: async ({ params, fetch }) => {
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.POST('/api/v1/orders/{id}/cancel-pending', {
			params: { path: { id: params.id } }
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to cancel this pending order.');
			return fail(response.status || 400, {
				message: parsed.message
			});
		}

		return {
			successMessage: 'Pending order cancelled and stock reservation released.'
		};
	}
};
