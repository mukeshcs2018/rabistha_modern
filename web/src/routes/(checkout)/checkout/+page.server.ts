import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { saveAddressFromFormAction } from '#lib/server/addresses.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, url, fetch }) => {
	const { user } = await parent();
	const addressId = url.searchParams.get('address_id')?.trim() || undefined;
	const paymentError = url.searchParams.get('payment_error')?.trim() || null;

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, error, response } = await client.GET('/api/v1/checkout/summary', {
		params: {
			query: addressId ? { address_id: addressId } : {}
		}
	});

	if (!response.ok || !data) {
		const parsed = extractApiError(error, 'Unable to load checkout summary.');
		return {
			user,
			summary: null,
			paymentError,
			loadError: parsed.message
		};
	}

	return {
		user,
		summary: data,
		paymentError,
		loadError: null
	};
};

export const actions: Actions = {
	createAddress: async ({ request, fetch }) => saveAddressFromFormAction(request, fetch),

	startPayment: async ({ request, fetch }) => {
		const data = await request.formData();
		const addressId = readFormString(data, 'address_id');
		const idempotencyKey = readFormString(data, 'idempotency_key');

		if (!addressId || !idempotencyKey) {
			return fail(422, {
				action: 'startPayment' as const,
				message: 'Select a delivery address before continuing to payment.',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: checkoutData,
			error,
			response
		} = await client.POST('/api/v1/checkout', {
			body: {
				address_id: addressId,
				idempotency_key: idempotencyKey
			}
		});

		if (!response.ok || !checkoutData) {
			const parsed = extractApiError(error, 'Unable to start Razorpay checkout.');
			return fail(response.status || 400, {
				action: 'startPayment' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'startPayment' as const,
			checkoutInit: checkoutData
		};
	},

	verifyPayment: async ({ request, fetch }) => {
		const data = await request.formData();
		const orderId = readFormString(data, 'order_id');
		const razorpayOrderId = readFormString(data, 'razorpay_order_id');
		const razorpayPaymentId = readFormString(data, 'razorpay_payment_id');
		const razorpaySignature = readFormString(data, 'razorpay_signature');

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: verifyData,
			error,
			response
		} = await client.POST('/api/v1/checkout/verify', {
			body: {
				order_id: orderId,
				razorpay_order_id: razorpayOrderId,
				razorpay_payment_id: razorpayPaymentId,
				razorpay_signature: razorpaySignature
			}
		});

		if (!response.ok || !verifyData) {
			const parsed = extractApiError(error, 'Unable to verify payment with Razorpay.');
			return fail(response.status || 400, {
				action: 'verifyPayment' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'verifyPayment' as const,
			verification: verifyData
		};
	},

	checkOrderStatus: async ({ request, fetch }) => {
		const data = await request.formData();
		const orderId = readFormString(data, 'order_id');
		if (!orderId) {
			return fail(400, {
				action: 'checkOrderStatus' as const,
				message: 'Missing order identifier.'
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: orderData,
			error,
			response
		} = await client.GET('/api/v1/orders/{id}', {
			params: { path: { id: orderId } }
		});

		if (!response.ok || !orderData) {
			const parsed = extractApiError(error, 'Unable to check order status.');
			return fail(response.status || 400, {
				action: 'checkOrderStatus' as const,
				message: parsed.message
			});
		}

		return {
			action: 'checkOrderStatus' as const,
			order: orderData.order
		};
	},

	cancelPendingOrder: async ({ request, fetch }) => {
		const data = await request.formData();
		const orderId = readFormString(data, 'order_id');
		if (!orderId) {
			return fail(400, {
				action: 'cancelPendingOrder' as const,
				message: 'Missing pending order identifier.'
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.POST('/api/v1/orders/{id}/cancel-pending', {
			params: { path: { id: orderId } }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to cancel pending order.');
			return fail(response.status || 400, {
				action: 'cancelPendingOrder' as const,
				message: parsed.message
			});
		}

		redirect(303, '/cart');
	}
};
