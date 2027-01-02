import { error, fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError, type ApiSchemas } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { parseRupeesInputToPaise } from '#lib/utils/orders.ts';

type AdminRefundItemInput = ApiSchemas['AdminRefundItemInput'];

export const load: PageServerLoad = async ({ parent, params, fetch }) => {
	const { user } = await parent();
	if (!user.permissions.includes('orders:read')) {
		return {
			user,
			allowed: false,
			detail: null
		};
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data,
		error: apiError,
		response
	} = await client.GET('/api/v1/admin/orders/{id}', {
		params: { path: { id: params.id } }
	});

	if (response.status === 404) {
		error(404, 'Order not found.');
	}

	if (!response.ok || !data) {
		const parsed = extractApiError(apiError, 'Unable to load admin order detail.');
		error(response.status || 500, parsed.message);
	}

	return {
		user,
		allowed: true,
		detail: data
	};
};

export const actions: Actions = {
	updateStatus: async ({ params, request, fetch }) => {
		const formData = await request.formData();
		const targetStatus = readFormString(formData, 'target_status');
		const trackingCarrier = readFormString(formData, 'tracking_carrier');
		const trackingNumber = readFormString(formData, 'tracking_number');
		const trackingUrl = readFormString(formData, 'tracking_url');

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.POST('/api/v1/admin/orders/{id}/status', {
			params: { path: { id: params.id } },
			body: {
				target_status: targetStatus,
				tracking_carrier: trackingCarrier || undefined,
				tracking_number: trackingNumber || undefined,
				tracking_url: trackingUrl || undefined
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update order status.');
			return fail(response.status || 400, {
				action: 'updateStatus' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'updateStatus' as const,
			successMessage: `Order status updated to ${targetStatus}.`
		};
	},

	cancelOrder: async ({ params, request, fetch }) => {
		const formData = await request.formData();
		const reason = readFormString(formData, 'reason');
		const restockItems = formData.get('restock_items') === 'on';

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.POST('/api/v1/admin/orders/{id}/cancel', {
			params: { path: { id: params.id } },
			body: {
				reason,
				restock_items: restockItems
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to cancel paid order.');
			return fail(response.status || 400, {
				action: 'cancelOrder' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'cancelOrder' as const,
			successMessage: 'Order cancelled and automatic refund submitted.'
		};
	},

	createRefund: async ({ params, request, fetch }) => {
		const formData = await request.formData();
		const reason = readFormString(formData, 'reason');
		const shippingRaw = readFormString(formData, 'shipping_refund_rupees');
		const customRaw = readFormString(formData, 'custom_amount_rupees');

		const shippingPaise = parseRupeesInputToPaise(shippingRaw);
		if (shippingPaise === null) {
			return fail(422, {
				action: 'createRefund' as const,
				message: 'Enter a valid non-negative rupee amount for shipping refund (up to 2 decimals).'
			});
		}

		let customAmountPaise: number | undefined;
		if (customRaw.trim().length > 0) {
			const parsedCustom = parseRupeesInputToPaise(customRaw);
			if (parsedCustom === null || parsedCustom <= 0) {
				return fail(422, {
					action: 'createRefund' as const,
					message: 'Custom refund adjustment must be a positive rupee amount (up to 2 decimals).'
				});
			}
			customAmountPaise = parsedCustom;
		}

		const items: AdminRefundItemInput[] = [];
		for (const [key, value] of formData.entries()) {
			if (!key.startsWith('item_qty_')) continue;
			const orderItemId = key.slice('item_qty_'.length);
			const qtyRaw = typeof value === 'string' ? value.trim() : '';
			const qty = Number(qtyRaw);
			if (!Number.isInteger(qty) || qty < 0) {
				return fail(422, {
					action: 'createRefund' as const,
					message: 'Item refund quantity must be a whole number.'
				});
			}
			if (qty > 0) {
				const restock = formData.get(`item_restock_${orderItemId}`) === 'on';
				items.push({ order_item_id: orderItemId, quantity: qty, restock });
			}
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data,
			error: apiError,
			response
		} = await client.POST('/api/v1/admin/orders/{id}/refunds', {
			params: { path: { id: params.id } },
			body: {
				reason,
				items,
				shipping_refund_paise: shippingPaise,
				...(customAmountPaise !== undefined ? { custom_amount_paise: customAmountPaise } : {})
			}
		});

		if (!response.ok || !data) {
			const parsed = extractApiError(apiError, 'Unable to issue refund.');
			return fail(response.status || 400, {
				action: 'createRefund' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'createRefund' as const,
			successMessage: data.credit_note
				? `${data.message} Credit Note: ${data.credit_note.credit_note_number}`
				: data.message
		};
	},

	retryRefund: async ({ request, fetch }) => {
		const formData = await request.formData();
		const refundId = readFormString(formData, 'refund_id');

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data,
			error: apiError,
			response
		} = await client.POST('/api/v1/admin/refunds/{id}/retry', {
			params: { path: { id: refundId } }
		});

		if (!response.ok || !data) {
			const parsed = extractApiError(apiError, 'Unable to retry refund.');
			return fail(response.status || 400, {
				action: 'retryRefund' as const,
				message: parsed.message
			});
		}

		return {
			action: 'retryRefund' as const,
			successMessage: data.credit_note
				? `${data.message} Credit Note: ${data.credit_note.credit_note_number}`
				: data.message
		};
	}
};
