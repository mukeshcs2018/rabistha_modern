import { error, fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { parseRupeesInputToPaise } from '#lib/utils/orders.ts';

export const load: PageServerLoad = async ({ parent, params, fetch }) => {
	const { user } = await parent();
	if (!user.permissions.includes('returns:read')) {
		return {
			user,
			allowed: false,
			returnRequest: null
		};
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data,
		error: apiError,
		response
	} = await client.GET('/api/v1/admin/returns/{id}', {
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
		user,
		allowed: true,
		returnRequest: data.return_request
	};
};

export const actions: Actions = {
	approve: async ({ params, request, fetch }) => {
		const formData = await request.formData();
		const reason = readFormString(formData, 'reason');
		const shippingRefundPaise = parseRupeesInputToPaise(
			readFormString(formData, 'shipping_refund_rupees')
		);

		if (shippingRefundPaise === null) {
			return fail(422, {
				action: 'approve' as const,
				message: 'Shipping refund must be a non-negative INR amount (up to 2 decimal places).'
			});
		}

		const restockItemIds: string[] = [];
		for (const [key, value] of formData.entries()) {
			if (key.startsWith('restock_item_') && value === 'on') {
				const orderItemId = key.slice('restock_item_'.length).trim();
				if (orderItemId) {
					restockItemIds.push(orderItemId);
				}
			}
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.POST('/api/v1/admin/returns/{id}/approve', {
			params: { path: { id: params.id } },
			body: {
				reason,
				restock_item_ids: restockItemIds,
				shipping_refund_paise: shippingRefundPaise
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to approve return request.');
			return fail(response.status || 400, {
				action: 'approve' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'approve' as const,
			successMessage:
				'Return approved, refund initiated through Razorpay, and GST Credit Note issued.'
		};
	},

	reject: async ({ params, request, fetch }) => {
		const formData = await request.formData();
		const reason = readFormString(formData, 'reason');

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.POST('/api/v1/admin/returns/{id}/reject', {
			params: { path: { id: params.id } },
			body: { reason }
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to reject return request.');
			return fail(response.status || 400, {
				action: 'reject' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'reject' as const,
			successMessage: 'Return request rejected and customer notified by email.'
		};
	}
};
