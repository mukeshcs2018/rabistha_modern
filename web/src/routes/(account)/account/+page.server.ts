import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { forwardAuthCookiesFromResponse, readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ parent, fetch }) => {
	const { user } = await parent();
	if (!user) {
		redirect(303, '/login');
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, response } = await client.GET('/api/v1/addresses');
	const addresses = response.ok && data ? data.addresses : [];

	return {
		user,
		addresses
	};
};

export const actions: Actions = {
	updateProfile: async ({ request, fetch }) => {
		const data = await request.formData();
		const fullName = readFormString(data, 'full_name');
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: updated,
			error,
			response
		} = await client.PATCH('/api/v1/me', {
			body: { full_name: fullName }
		});

		if (!response.ok || !updated) {
			const parsed = extractApiError(error, 'Unable to update profile.');
			return fail(response.status || 400, {
				section: 'profile' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			section: 'profile' as const,
			successMessage: 'Profile updated.'
		};
	},

	createAddress: async ({ request, fetch }) => {
		const data = await request.formData();
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: created,
			error,
			response
		} = await client.POST('/api/v1/addresses', {
			body: {
				label: readFormString(data, 'label'),
				recipient_name: readFormString(data, 'recipient_name'),
				phone: readFormString(data, 'phone'),
				line1: readFormString(data, 'line1'),
				line2: readFormString(data, 'line2') || null,
				landmark: readFormString(data, 'landmark') || null,
				city: readFormString(data, 'city'),
				state: readFormString(data, 'state'),
				pincode: readFormString(data, 'pincode'),
				is_default: data.get('is_default') === 'on'
			}
		});

		if (!response.ok || !created) {
			const parsed = extractApiError(error, 'Unable to save address.');
			return fail(response.status || 400, {
				section: 'address' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			section: 'address' as const,
			successMessage: 'Delivery address saved.'
		};
	},

	setDefaultAddress: async ({ request, fetch }) => {
		const data = await request.formData();
		const id = readFormString(data, 'address_id');
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.PATCH('/api/v1/addresses/{id}', {
			params: { path: { id } },
			body: { is_default: true }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to update default address.');
			return fail(response.status || 400, {
				section: 'address' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			section: 'address' as const,
			successMessage: 'Default delivery address updated.'
		};
	},

	deleteAddress: async ({ request, fetch }) => {
		const data = await request.formData();
		const id = readFormString(data, 'address_id');
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.DELETE('/api/v1/addresses/{id}', {
			params: { path: { id } }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to delete address.');
			return fail(response.status || 400, {
				section: 'address' as const,
				message: parsed.message,
				fields: null
			});
		}

		return {
			section: 'address' as const,
			successMessage: 'Delivery address removed.'
		};
	},

	revokeOtherSessions: async ({ fetch }) => {
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: resData,
			error,
			response
		} = await client.POST('/api/v1/auth/sessions/revoke-all', {
			body: { include_current: false }
		});

		if (!response.ok || !resData) {
			const parsed = extractApiError(error, 'Unable to revoke other sessions.');
			return fail(response.status || 400, {
				section: 'sessions' as const,
				message: parsed.message,
				fields: null
			});
		}

		return {
			section: 'sessions' as const,
			successMessage: `Signed out of ${resData.revoked_count} other session(s).`
		};
	},

	logout: async ({ fetch, cookies }) => {
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.POST('/api/v1/auth/logout');

		if (!response.ok && response.status !== 401) {
			const parsed = extractApiError(error, 'Unable to sign out.');
			return fail(response.status || 400, {
				section: 'sessions' as const,
				message: parsed.message,
				fields: null
			});
		}

		forwardAuthCookiesFromResponse(response, cookies);
		cookies.delete('rabistha_session', { path: '/' });
		cookies.delete('__Host-rabistha_session', { path: '/' });
		redirect(303, '/login');
	}
};
