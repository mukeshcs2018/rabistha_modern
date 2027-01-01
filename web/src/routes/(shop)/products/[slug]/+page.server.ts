import { error, fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { forwardAuthCookiesFromResponse, readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { checkShippingQuoteAction } from '#lib/server/shipping.ts';
import { parseMeasurementsFormData } from '#lib/utils/measurements.ts';

export const load: PageServerLoad = async ({ params, url, cookies, fetch }) => {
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

	const hasSession =
		Boolean(cookies.get('__Host-rabistha_session')) || Boolean(cookies.get('rabistha_session'));

	let isWishlisted = false;
	let measurementProfiles: import('#lib/api/client.ts').ApiSchemas['CustomerMeasurementProfileDto'][] =
		[];

	if (hasSession) {
		const [wishlistRes, profilesRes] = await Promise.all([
			client.GET('/api/v1/wishlist').catch(() => null),
			product.allow_custom_size
				? client.GET('/api/v1/account/measurements').catch(() => null)
				: Promise.resolve(null)
		]);

		if (wishlistRes?.response.ok && wishlistRes.data) {
			isWishlisted = wishlistRes.data.items.some((item) => item.product_id === product.id);
		}
		if (profilesRes?.response.ok && profilesRes.data) {
			measurementProfiles = profilesRes.data.profiles;
		}
	}

	return {
		product,
		selectedColor,
		isWishlisted,
		measurementProfiles,
		canonicalUrl: `${url.origin}/products/${product.slug}`
	};
};

export const actions: Actions = {
	addToBag: async ({ request, fetch, cookies }) => {
		const data = await request.formData();
		const variantId = readFormString(data, 'variant_id');
		const quantityRaw = Number.parseInt(readFormString(data, 'quantity') || '1', 10);
		const quantity = Number.isFinite(quantityRaw) && quantityRaw > 0 ? quantityRaw : 1;
		const isCustom = readFormString(data, 'size_mode') === 'custom';

		if (!variantId) {
			return fail(400, {
				action: 'addToBag' as const,
				message: 'Please select a colourway and size first.',
				fields: null
			});
		}

		let measurements = undefined;
		let customNote: string | null = null;
		if (isCustom) {
			const parsed = parseMeasurementsFormData(data);
			if (!parsed.ok) {
				return fail(422, {
					action: 'addToBag' as const,
					sizeMode: 'custom' as const,
					message: parsed.message,
					fields: parsed.fields
				});
			}
			measurements = parsed.measurements;
			customNote = readFormString(data, 'custom_note') || null;
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: cartData,
			error: apiError,
			response
		} = await client.POST('/api/v1/cart/items', {
			body: {
				variant_id: variantId,
				quantity,
				is_custom_size: isCustom,
				measurements: measurements ?? null,
				custom_note: customNote,
				client_type: 'web'
			}
		});

		forwardAuthCookiesFromResponse(response, cookies);

		if (!response.ok || !cartData) {
			const parsed = extractApiError(apiError, 'Unable to add item to bag.');
			return fail(response.status || 400, {
				action: 'addToBag' as const,
				sizeMode: isCustom ? ('custom' as const) : ('standard' as const),
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'addToBag' as const,
			sizeMode: isCustom ? ('custom' as const) : ('standard' as const),
			addedCount: cartData.cart.item_count,
			successMessage: isCustom
				? 'Custom-size piece added to your shopping bag.'
				: 'Added to your shopping bag.'
		};
	},

	toggleWishlist: async ({ request, fetch, url, cookies }) => {
		const hasSession =
			Boolean(cookies.get('__Host-rabistha_session')) || Boolean(cookies.get('rabistha_session'));
		if (!hasSession) {
			const nextTarget = encodeURIComponent(`${url.pathname}${url.search}`);
			redirect(303, `/login?next=${nextTarget}`);
		}

		const data = await request.formData();
		const productId = readFormString(data, 'product_id');
		const preferredVariantId = readFormString(data, 'preferred_variant_id') || null;
		const currentlySaved = readFormString(data, 'currently_saved') === 'true';

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const res = currentlySaved
			? await client.DELETE('/api/v1/wishlist/{product_id}', {
					params: { path: { product_id: productId } }
				})
			: await client.PUT('/api/v1/wishlist/{product_id}', {
					params: { path: { product_id: productId } },
					body: { preferred_variant_id: preferredVariantId }
				});

		if (res.response.status === 401) {
			const nextTarget = encodeURIComponent(`${url.pathname}${url.search}`);
			redirect(303, `/login?next=${nextTarget}`);
		}

		if (!res.response.ok) {
			const parsed = extractApiError(res.error, 'Unable to update wishlist.');
			return fail(res.response.status || 400, {
				action: 'toggleWishlist' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			action: 'toggleWishlist' as const,
			isWishlisted: !currentlySaved,
			successMessage: currentlySaved ? 'Removed from wishlist.' : 'Saved to your wishlist.'
		};
	},
	checkShipping: async ({ request, fetch }) => checkShippingQuoteAction(request, fetch)
};
