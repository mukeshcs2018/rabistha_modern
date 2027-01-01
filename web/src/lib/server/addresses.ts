import { fail } from '@sveltejs/kit';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

export async function saveAddressFromFormAction(request: Request, fetch: typeof globalThis.fetch) {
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
		createdAddress: created.address,
		successMessage: 'Delivery address saved.'
	};
}
