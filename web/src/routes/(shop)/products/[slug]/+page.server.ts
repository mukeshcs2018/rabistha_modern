import { error, redirect } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

export const load: PageServerLoad = async ({ params, url, fetch }) => {
	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data,
		error: apiError,
		response
	} = await client.GET('/api/v1/products/{slug}', {
		params: { path: { slug: params.slug } }
	});

	if (response.status === 404) {
		error(404, 'Product not found.');
	}

	if (!response.ok || !data) {
		const parsed = extractApiError(apiError, 'Unable to load product.');
		error(response.status || 502, parsed.message);
	}

	if (data.redirect_to_slug) {
		redirect(301, `/products/${encodeURIComponent(data.redirect_to_slug)}${url.search}`);
	}

	if (!data.product) {
		error(404, 'Product not found.');
	}

	const product = data.product;
	const requestedColor = url.searchParams.get('color')?.trim();
	const matchedColor = requestedColor
		? product.colors.find((c) => c.color_name.toLowerCase() === requestedColor.toLowerCase())
		: undefined;
	const fallbackColor = product.colors.find((c) => c.in_stock) ?? product.colors[0];
	const selectedColor = matchedColor?.color_name ?? fallbackColor?.color_name ?? '';

	return {
		product,
		selectedColor,
		canonicalUrl: `${url.origin}/products/${product.slug}`
	};
};
