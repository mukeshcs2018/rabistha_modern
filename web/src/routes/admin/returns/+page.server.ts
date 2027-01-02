import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

const ALLOWED_RETURN_STATUSES = new Set(['requested', 'approved', 'completed', 'rejected']);

export const load: PageServerLoad = async ({ parent, fetch, url }) => {
	const { user } = await parent();
	const cursor = url.searchParams.get('cursor')?.trim() || undefined;
	const rawStatus = url.searchParams.get('status')?.trim() || '';
	const status = ALLOWED_RETURN_STATUSES.has(rawStatus) ? rawStatus : undefined;
	const q = url.searchParams.get('q')?.trim() || undefined;

	const filters = {
		status: status ?? '',
		q: q ?? ''
	};

	if (!user.permissions.includes('returns:read')) {
		return {
			user,
			allowed: false,
			returns: [],
			nextCursor: null,
			settings: null,
			filters,
			loadError: null
		};
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const [returnsRes, settingsRes] = await Promise.all([
		client.GET('/api/v1/admin/returns', {
			params: {
				query: {
					limit: 20,
					...(cursor ? { cursor } : {}),
					...(status ? { status } : {}),
					...(q ? { q } : {})
				}
			}
		}),
		client.GET('/api/v1/admin/returns/settings')
	]);

	if (!returnsRes.response.ok || !returnsRes.data) {
		const parsed = extractApiError(returnsRes.error, 'Failed to load customer return requests.');
		return {
			user,
			allowed: true,
			returns: [],
			nextCursor: null,
			settings: settingsRes.data?.settings ?? null,
			filters,
			loadError: parsed.message
		};
	}

	return {
		user,
		allowed: true,
		returns: returnsRes.data.items,
		nextCursor: returnsRes.data.next_cursor ?? null,
		settings: settingsRes.data?.settings ?? null,
		filters,
		loadError: null
	};
};

export const actions: Actions = {
	updateSettings: async ({ request, fetch }) => {
		const formData = await request.formData();
		const windowDays = Number.parseInt(readFormString(formData, 'return_window_days'), 10);
		const maxPhotos = Number.parseInt(readFormString(formData, 'max_photos_per_return'), 10);

		if (!Number.isFinite(windowDays) || !Number.isFinite(maxPhotos)) {
			return fail(422, {
				action: 'updateSettings' as const,
				message: 'Enter valid numbers for return window days and max photos.'
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PUT('/api/v1/admin/returns/settings', {
			body: {
				return_window_days: windowDays,
				max_photos_per_return: maxPhotos
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update return policy settings.');
			return fail(response.status || 400, {
				action: 'updateSettings' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'updateSettings' as const,
			successMessage: `Return policy updated (${windowDays} days, max ${maxPhotos} photos).`
		};
	}
};
