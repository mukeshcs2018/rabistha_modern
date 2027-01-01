import type { LayoutServerLoad } from './$types';
import { createApiClient } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: LayoutServerLoad = async ({ cookies, fetch }) => {
	const hasSessionCookie =
		Boolean(cookies.get('__Host-rabistha_session')) || Boolean(cookies.get('rabistha_session'));
	const hasCartCookie =
		Boolean(cookies.get('__Host-rabistha_cart')) || Boolean(cookies.get('rabistha_cart'));

	if (!hasSessionCookie && !hasCartCookie) {
		return {
			bagCount: 0
		};
	}

	try {
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { data, response } = await client.GET('/api/v1/cart');
		if (!response.ok || !data) {
			return { bagCount: 0 };
		}
		return {
			bagCount: data.cart.item_count
		};
	} catch {
		return {
			bagCount: 0
		};
	}
};
