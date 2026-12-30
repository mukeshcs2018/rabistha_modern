import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, fetch, url }) => {
	const { user } = await parent();
	const cursor = url.searchParams.get('cursor')?.trim() || undefined;
	const action = url.searchParams.get('action')?.trim() || undefined;

	if (!user.permissions.includes('audit_log:read')) {
		return {
			user,
			allowed: false,
			entries: [],
			nextCursor: null,
			filters: { action: action ?? '' },
			loadError: null
		};
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, error, response } = await client.GET('/api/v1/admin/audit-logs', {
		params: {
			query: {
				limit: 25,
				...(cursor ? { cursor } : {}),
				...(action ? { action } : {})
			}
		}
	});

	if (!response.ok || !data) {
		const parsed = extractApiError(error, 'Failed to load audit log.');
		return {
			user,
			allowed: true,
			entries: [],
			nextCursor: null,
			filters: { action: action ?? '' },
			loadError: parsed.message
		};
	}

	return {
		user,
		allowed: true,
		entries: data.entries,
		nextCursor: data.next_cursor ?? null,
		filters: { action: action ?? '' },
		loadError: null
	};
};
