import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

const ALLOWED_STATUSES = new Set([
	'pending',
	'paid',
	'processing',
	'shipped',
	'delivered',
	'expired',
	'cancelled'
]);

function parseOptionalBool(raw: string | null | undefined): boolean | undefined {
	if (raw === 'true') return true;
	if (raw === 'false') return false;
	return undefined;
}

export const load: PageServerLoad = async ({ parent, fetch, url }) => {
	const { user } = await parent();
	const cursor = url.searchParams.get('cursor')?.trim() || undefined;
	const rawStatus = url.searchParams.get('status')?.trim() || '';
	const status = ALLOWED_STATUSES.has(rawStatus) ? rawStatus : undefined;
	const q = url.searchParams.get('q')?.trim() || undefined;
	const rawCustom = url.searchParams.get('has_custom_items')?.trim() || '';
	const hasCustomItems = parseOptionalBool(rawCustom);
	const attentionOnly = url.searchParams.get('attention_only') === 'true';

	const filters = {
		status: status ?? '',
		q: q ?? '',
		hasCustomItems: hasCustomItems === undefined ? '' : String(hasCustomItems),
		attentionOnly
	};

	if (!user.permissions.includes('orders:read')) {
		return {
			user,
			allowed: false,
			orders: [],
			nextCursor: null,
			failedRefundCount: 0,
			failedWebhookCount: 0,
			webhooks: [],
			filters,
			loadError: null
		};
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const [ordersRes, webhooksRes] = await Promise.all([
		client.GET('/api/v1/admin/orders', {
			params: {
				query: {
					limit: 20,
					...(cursor ? { cursor } : {}),
					...(status ? { status } : {}),
					...(q ? { q } : {}),
					...(hasCustomItems !== undefined ? { has_custom_items: hasCustomItems } : {}),
					...(attentionOnly ? { attention_only: true } : {})
				}
			}
		}),
		client.GET('/api/v1/admin/payments/webhooks', {
			params: {
				query: {
					limit: 20,
					...(attentionOnly ? { status: 'failed' } : {})
				}
			}
		})
	]);

	if (!ordersRes.response.ok || !ordersRes.data) {
		const parsed = extractApiError(ordersRes.error, 'Failed to load orders.');
		return {
			user,
			allowed: true,
			orders: [],
			nextCursor: null,
			failedRefundCount: 0,
			failedWebhookCount: 0,
			webhooks: webhooksRes.data?.items ?? [],
			filters,
			loadError: parsed.message
		};
	}

	return {
		user,
		allowed: true,
		orders: ordersRes.data.items,
		nextCursor: ordersRes.data.next_cursor ?? null,
		failedRefundCount: ordersRes.data.failed_refund_count,
		failedWebhookCount: ordersRes.data.failed_webhook_count,
		webhooks: webhooksRes.data?.items ?? [],
		filters,
		loadError: null
	};
};

export const actions: Actions = {
	retryWebhook: async ({ request, fetch }) => {
		const formData = await request.formData();
		const id = readFormString(formData, 'webhook_id');
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { data, error, response } = await client.POST(
			'/api/v1/admin/payments/webhooks/{id}/retry',
			{
				params: { path: { id } }
			}
		);
		if (!response.ok || !data) {
			const parsed = extractApiError(error, 'Unable to re-queue webhook event.');
			return fail(response.status || 400, { message: parsed.message });
		}
		return { successMessage: data.message };
	}
};
