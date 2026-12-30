import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { forwardAuthCookiesFromResponse } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, '/login');
	}
	return { user };
};

export const actions: Actions = {
	logout: async ({ fetch, cookies }) => {
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.POST('/api/v1/auth/logout');

		if (!response.ok && response.status !== 401) {
			const parsed = extractApiError(error, 'Unable to sign out.');
			return fail(response.status || 400, { message: parsed.message });
		}

		forwardAuthCookiesFromResponse(response, cookies);
		cookies.delete('rabistha_session', { path: '/' });
		cookies.delete('__Host-rabistha_session', { path: '/' });
		redirect(303, '/login');
	}
};
