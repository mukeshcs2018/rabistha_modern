import { fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError, type ApiSchemas } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

type RoleName = ApiSchemas['RoleNameDto'];

function parseRole(raw: string | null | undefined): RoleName | undefined {
	if (raw === 'customer' || raw === 'staff' || raw === 'admin') {
		return raw;
	}
	return undefined;
}

function parseBlocked(raw: string | null | undefined): boolean | undefined {
	if (raw === 'true') return true;
	if (raw === 'false') return false;
	return undefined;
}

export const load: PageServerLoad = async ({ parent, fetch, url }) => {
	const { user } = await parent();
	const cursor = url.searchParams.get('cursor')?.trim() || undefined;
	const role = parseRole(url.searchParams.get('role'));
	const isBlocked = parseBlocked(url.searchParams.get('is_blocked'));
	const q = url.searchParams.get('q')?.trim() || undefined;

	if (!user.permissions.includes('users:read')) {
		return {
			user,
			allowed: false,
			users: [],
			nextCursor: null,
			filters: {
				role: role ?? '',
				isBlocked: url.searchParams.get('is_blocked') ?? '',
				q: q ?? ''
			},
			loadError: null
		};
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, error, response } = await client.GET('/api/v1/admin/users', {
		params: {
			query: {
				limit: 20,
				...(cursor ? { cursor } : {}),
				...(role ? { role } : {}),
				...(isBlocked !== undefined ? { is_blocked: isBlocked } : {}),
				...(q ? { q } : {})
			}
		}
	});

	if (!response.ok || !data) {
		const parsed = extractApiError(error, 'Failed to load user accounts.');
		return {
			user,
			allowed: true,
			users: [],
			nextCursor: null,
			filters: {
				role: role ?? '',
				isBlocked: url.searchParams.get('is_blocked') ?? '',
				q: q ?? ''
			},
			loadError: parsed.message
		};
	}

	return {
		user,
		allowed: true,
		users: data.users,
		nextCursor: data.next_cursor ?? null,
		filters: {
			role: role ?? '',
			isBlocked: url.searchParams.get('is_blocked') ?? '',
			q: q ?? ''
		},
		loadError: null
	};
};

export const actions: Actions = {
	blockUser: async ({ request, fetch }) => {
		const formData = await request.formData();
		const id = readFormString(formData, 'user_id');
		const reason = readFormString(formData, 'reason');

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.POST('/api/v1/admin/users/{id}/block', {
			params: { path: { id } },
			body: { reason }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to block user.');
			return fail(response.status || 400, { message: parsed.message });
		}

		return { successMessage: 'User account blocked and sessions revoked.' };
	},

	unblockUser: async ({ request, fetch }) => {
		const formData = await request.formData();
		const id = readFormString(formData, 'user_id');

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.POST('/api/v1/admin/users/{id}/unblock', {
			params: { path: { id } }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to unblock user.');
			return fail(response.status || 400, { message: parsed.message });
		}

		return { successMessage: 'User account unblocked.' };
	},

	setRoles: async ({ request, fetch }) => {
		const formData = await request.formData();
		const id = readFormString(formData, 'user_id');
		const roles: RoleName[] = [];
		for (const item of formData.getAll('roles')) {
			if (typeof item === 'string') {
				const parsedRole = parseRole(item);
				if (parsedRole && !roles.includes(parsedRole)) {
					roles.push(parsedRole);
				}
			}
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.PUT('/api/v1/admin/users/{id}/roles', {
			params: { path: { id } },
			body: { roles }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to update user roles.');
			return fail(response.status || 400, { message: parsed.message });
		}

		return { successMessage: 'User roles updated.' };
	}
};
