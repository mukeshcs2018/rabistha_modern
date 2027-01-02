import { error, fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { uploadLocalReturnPhotoViaApi } from '#lib/server/returns.ts';
import { validateReturnPhotoFiles } from '#lib/utils/returns.ts';

export const load: PageServerLoad = async ({ parent, params, url, fetch }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, `/login?next=/orders/${params.id}`);
	}

	const paymentState = url.searchParams.get('payment')?.trim() || null;
	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const [{ data, error: apiError, response }, settingsRes] = await Promise.all([
		client.GET('/api/v1/orders/{id}', {
			params: { path: { id: params.id } }
		}),
		client.GET('/api/v1/returns/settings')
	]);

	if (response.status === 404) {
		error(404, 'Order not found.');
	}

	if (!response.ok || !data) {
		const parsed = extractApiError(apiError, 'Unable to load order details.');
		error(response.status || 500, parsed.message);
	}

	const returnSettings = settingsRes.data?.settings ?? {
		return_window_days: 3,
		max_photos_per_return: 5,
		private_storage_mode: 'local',
		updated_at: data.order.created_at
	};

	return {
		order: data.order,
		returnSettings,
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
				action: 'cancelPending' as const,
				message: parsed.message
			});
		}

		return {
			action: 'cancelPending' as const,
			successMessage: 'Pending order cancelled and stock reservation released.'
		};
	},

	submitReturn: async ({ params, request, fetch }) => {
		const formData = await request.formData();
		const reasonCategory = readFormString(formData, 'reason_category') || 'defective';
		const customerNote = readFormString(formData, 'customer_note');
		const rawPresigned = readFormString(formData, 'presigned_photo_ids');

		const items: Array<{ order_item_id: string; quantity: number }> = [];
		for (const [key, value] of formData.entries()) {
			if (!key.startsWith('return_qty_')) continue;
			const orderItemId = key.slice('return_qty_'.length).trim();
			if (!orderItemId) continue;
			if (typeof value !== 'string') continue;
			const qty = Number.parseInt(value.trim(), 10);
			if (Number.isFinite(qty) && qty > 0) {
				items.push({ order_item_id: orderItemId, quantity: qty });
			}
		}

		if (items.length === 0) {
			return fail(422, {
				action: 'submitReturn' as const,
				message: 'Select at least 1 garment unit to return.'
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const settingsRes = await client.GET('/api/v1/returns/settings');
		const maxPhotos = settingsRes.data?.settings.max_photos_per_return ?? 5;

		let photoIds = rawPresigned
			.split(',')
			.map((id) => id.trim())
			.filter(Boolean);

		if (photoIds.length === 0) {
			const uploadedFiles = formData
				.getAll('photos')
				.filter((entry): entry is File => entry instanceof File && entry.size > 0);
			const fileErr = validateReturnPhotoFiles(uploadedFiles, maxPhotos);
			if (fileErr) {
				return fail(422, {
					action: 'submitReturn' as const,
					message: fileErr
				});
			}

			photoIds = [];
			for (const file of uploadedFiles) {
				const uploaded = await uploadLocalReturnPhotoViaApi(fetch, params.id, file);
				if ('errorStatus' in uploaded) {
					return fail(uploaded.errorStatus, {
						action: 'submitReturn' as const,
						message: uploaded.message
					});
				}
				photoIds.push(uploaded.photo_id);
			}
		}

		if (photoIds.length === 0 || photoIds.length > maxPhotos) {
			return fail(422, {
				action: 'submitReturn' as const,
				message: `Attach between 1 and ${maxPhotos} evidence photos.`
			});
		}

		const {
			data,
			error: apiError,
			response
		} = await client.POST('/api/v1/orders/{id}/returns', {
			params: { path: { id: params.id } },
			body: {
				reason_category: reasonCategory,
				customer_note: customerNote,
				items,
				photo_ids: photoIds
			}
		});

		if (!response.ok || !data) {
			const parsed = extractApiError(apiError, 'Unable to submit return request.');
			return fail(response.status || 400, {
				action: 'submitReturn' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		redirect(303, `/account/returns/${data.return_request.id}?submitted=1`);
	}
};
