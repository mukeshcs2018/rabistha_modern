import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { parseMeasurementsFormData } from '#lib/utils/measurements.ts';

export const load: PageServerLoad = async ({ parent, fetch, setHeaders }) => {
	setHeaders({ 'cache-control': 'no-store, private' });
	const { user } = await parent();
	if (!user) {
		redirect(303, '/login?next=%2Faccount%2Fmeasurements');
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, error, response } = await client.GET('/api/v1/account/measurements');
	if (!response.ok || !data) {
		const parsed = extractApiError(error, 'Unable to load saved measurements.');
		return {
			user,
			profiles: [],
			loadError: parsed.message
		};
	}

	return {
		user,
		profiles: data.profiles,
		loadError: null
	};
};

export const actions: Actions = {
	createProfile: async ({ request, fetch }) => {
		const data = await request.formData();
		const label = readFormString(data, 'label');
		const parsed = parseMeasurementsFormData(data);
		if (!parsed.ok) {
			return fail(422, {
				label,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.POST('/api/v1/account/measurements', {
			body: {
				label,
				measurements: parsed.measurements
			}
		});

		if (!response.ok) {
			const errParsed = extractApiError(error, 'Unable to save measurement profile.');
			return fail(response.status || 400, {
				label,
				message: errParsed.message,
				fields: errParsed.fields
			});
		}

		return {
			successMessage: 'Measurement profile saved.'
		};
	},

	deleteProfile: async ({ request, fetch }) => {
		const data = await request.formData();
		const id = readFormString(data, 'profile_id');
		if (!id) {
			return fail(400, { message: 'Missing measurement profile ID.', fields: null });
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.DELETE('/api/v1/account/measurements/{id}', {
			params: { path: { id } }
		});
		if (!response.ok) {
			const errParsed = extractApiError(error, 'Unable to delete measurement profile.');
			return fail(response.status || 400, {
				message: errParsed.message,
				fields: errParsed.fields
			});
		}

		return {
			successMessage: 'Measurement profile removed.'
		};
	}
};
