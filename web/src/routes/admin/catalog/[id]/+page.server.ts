import { error, fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError, type ApiSchemas } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { parseInrInputToPaise } from '#lib/utils/format.ts';

type SizeCode = ApiSchemas['SizeCodeDto'];
type ProductStatus = ApiSchemas['ProductStatusDto'];

const VALID_SIZES: readonly SizeCode[] = ['XS', 'S', 'M', 'L', 'XL', 'XXL', 'FREE'];

function parseSize(raw: string): SizeCode | null {
	const upper = raw.trim().toUpperCase();
	return VALID_SIZES.find((s) => s === upper) ?? null;
}

function parseStatus(raw: string): ProductStatus | null {
	if (raw === 'draft' || raw === 'published' || raw === 'archived') {
		return raw;
	}
	return null;
}

function parseOptionalInt(raw: string): number | undefined {
	if (!raw) return undefined;
	const parsed = Number.parseInt(raw, 10);
	return Number.isSafeInteger(parsed) ? parsed : undefined;
}

export const load: PageServerLoad = async ({ parent, params, fetch }) => {
	const { user } = await parent();
	if (!user.permissions.includes('catalog:read')) {
		error(403, 'Missing catalog:read permission.');
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const [prodRes, catRes] = await Promise.all([
		client.GET('/api/v1/admin/products/{id}', {
			params: { path: { id: params.id } }
		}),
		client.GET('/api/v1/admin/categories')
	]);

	if (prodRes.response.status === 404) {
		error(404, 'Product not found.');
	}

	if (!prodRes.response.ok || !prodRes.data) {
		const parsed = extractApiError(prodRes.error, 'Unable to load product details.');
		error(prodRes.response.status || 502, parsed.message);
	}

	return {
		user,
		product: prodRes.data.product,
		categories: catRes.data?.categories ?? []
	};
};

export const actions: Actions = {
	saveProduct: async ({ request, params, fetch }) => {
		const formData = await request.formData();
		const netQtyRaw = readFormString(formData, 'net_quantity');
		const netQty = Number.parseInt(netQtyRaw || '1', 10);

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PATCH('/api/v1/admin/products/{id}', {
			params: { path: { id: params.id } },
			body: {
				category_id: readFormString(formData, 'category_id'),
				title: readFormString(formData, 'title'),
				slug: readFormString(formData, 'slug'),
				subtitle: readFormString(formData, 'subtitle'),
				description: readFormString(formData, 'description'),
				fabric: readFormString(formData, 'fabric'),
				embroidery: readFormString(formData, 'embroidery'),
				allow_custom_size: formData.get('allow_custom_size') === 'on',
				is_featured: formData.get('is_featured') === 'on',
				generic_name: readFormString(formData, 'generic_name'),
				net_quantity: Number.isFinite(netQty) ? netQty : 0,
				material: readFormString(formData, 'material'),
				care_instructions: readFormString(formData, 'care_instructions'),
				country_of_origin: readFormString(formData, 'country_of_origin'),
				manufacturer_details: readFormString(formData, 'manufacturer_details'),
				consumer_care_contact: readFormString(formData, 'consumer_care_contact'),
				manufacture_month_year: readFormString(formData, 'manufacture_month_year'),
				hsn_code: readFormString(formData, 'hsn_code')
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to save product details.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return { successMessage: 'Product details and disclosures saved.' };
	},

	setStatus: async ({ request, params, fetch }) => {
		const formData = await request.formData();
		const targetStatus = parseStatus(readFormString(formData, 'status'));
		if (!targetStatus) {
			return fail(400, { message: 'Invalid target product status.', fields: null });
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PATCH('/api/v1/admin/products/{id}', {
			params: { path: { id: params.id } },
			body: { status: targetStatus }
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update publication status.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return { successMessage: `Product status changed to "${targetStatus}".` };
	},

	addVariant: async ({ request, params, fetch }) => {
		const formData = await request.formData();
		const size_code = parseSize(readFormString(formData, 'size_code'));
		const price_paise = parseInrInputToPaise(readFormString(formData, 'price_inr'));
		const mrp_paise = parseInrInputToPaise(readFormString(formData, 'mrp_inr'));
		const stock_qty = parseOptionalInt(readFormString(formData, 'stock_qty')) ?? -1;
		const weight_grams = parseOptionalInt(readFormString(formData, 'weight_grams')) ?? 400;
		const sort_order = parseOptionalInt(readFormString(formData, 'sort_order')) ?? 0;

		if (!size_code || price_paise === null || mrp_paise === null) {
			return fail(400, {
				message: 'Enter a valid size and Rupee amount (up to 2 decimal places).',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data,
			error: apiError,
			response
		} = await client.POST('/api/v1/admin/products/{id}/variants', {
			params: { path: { id: params.id } },
			body: {
				sku: readFormString(formData, 'sku'),
				color_name: readFormString(formData, 'color_name'),
				color_hex: readFormString(formData, 'color_hex'),
				size_code,
				price_paise,
				mrp_paise,
				stock_qty,
				weight_grams,
				sort_order,
				is_active: true
			}
		});

		if (!response.ok || !data) {
			const parsed = extractApiError(apiError, 'Unable to create variant.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: `Variant ${data.variant.sku} (${data.variant.color_name} / ${data.variant.size_code}) created.`,
			variantHistory: {
				sku: data.variant.sku,
				points: data.price_history
			}
		};
	},

	updateVariant: async ({ request, fetch }) => {
		const formData = await request.formData();
		const variantId = readFormString(formData, 'variant_id');
		const price_paise = parseInrInputToPaise(readFormString(formData, 'price_inr'));
		const mrp_paise = parseInrInputToPaise(readFormString(formData, 'mrp_inr'));
		const stock_qty = parseOptionalInt(readFormString(formData, 'stock_qty'));
		const weight_grams = parseOptionalInt(readFormString(formData, 'weight_grams'));

		if (price_paise === null || mrp_paise === null || stock_qty === undefined) {
			return fail(400, {
				message: 'Enter valid Rupee prices and non-negative integer stock quantity.',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data,
			error: apiError,
			response
		} = await client.PATCH('/api/v1/admin/variants/{variant_id}', {
			params: { path: { variant_id: variantId } },
			body: {
				price_paise,
				mrp_paise,
				stock_qty,
				...(weight_grams !== undefined ? { weight_grams } : {}),
				is_active: formData.get('is_active') === 'on'
			}
		});

		if (!response.ok || !data) {
			const parsed = extractApiError(apiError, 'Unable to update variant.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: `Variant ${data.variant.sku} updated.`,
			variantHistory: {
				sku: data.variant.sku,
				points: data.price_history
			}
		};
	},

	uploadMedia: async ({ request, params, fetch }) => {
		const incoming = await request.formData();
		const fileEntry = incoming.get('file');
		if (!(fileEntry instanceof File) || fileEntry.size === 0) {
			return fail(400, {
				message: 'Select a JPEG, PNG, or WebP garment photo before uploading.',
				fields: null
			});
		}

		const outbound = new FormData();
		outbound.append('file', fileEntry, fileEntry.name || 'garment.jpg');
		outbound.append('color_name', readFormString(incoming, 'color_name'));
		outbound.append('alt_text', readFormString(incoming, 'alt_text'));
		if (incoming.get('is_primary') === 'on') {
			outbound.append('is_primary', 'true');
		}
		const sortRaw = readFormString(incoming, 'sort_order');
		if (sortRaw) {
			outbound.append('sort_order', sortRaw);
		}

		const targetUrl = `${getServerEnv().apiInternalUrl.replace(/\/+$/, '')}/api/v1/admin/products/${encodeURIComponent(params.id)}/media`;
		const response = await fetch(targetUrl, {
			method: 'POST',
			body: outbound
		});

		if (!response.ok) {
			const parsedJson: unknown = await response.json().catch(() => null);
			const parsed = extractApiError(parsedJson, 'Unable to upload garment photo.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage:
				'Photo uploaded and queued for background WebP conversion. Refresh in a moment if status is still processing.'
		};
	},

	updateMedia: async ({ request, fetch }) => {
		const formData = await request.formData();
		const mediaId = readFormString(formData, 'media_id');
		const color_name = readFormString(formData, 'color_name');
		const alt_text = readFormString(formData, 'alt_text');
		const sort_order = parseOptionalInt(readFormString(formData, 'sort_order')) ?? 0;

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PATCH('/api/v1/admin/media/{media_id}', {
			params: { path: { media_id: mediaId } },
			body: {
				color_name,
				alt_text,
				is_primary: formData.get('is_primary') === 'on',
				sort_order
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update photo details.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return { successMessage: 'Photo metadata updated.' };
	},

	moveMedia: async ({ request, params, fetch }) => {
		const formData = await request.formData();
		const orderedRaw = readFormString(formData, 'ordered_ids');
		const ordered_ids = orderedRaw
			.split(',')
			.map((id) => id.trim())
			.filter(Boolean);

		if (ordered_ids.length === 0) {
			return fail(400, { message: 'No media items provided to reorder.', fields: null });
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PUT(
			'/api/v1/admin/products/{id}/media/reorder',
			{
				params: { path: { id: params.id } },
				body: { ordered_ids }
			}
		);

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to reorder garment photos.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return { successMessage: 'Gallery order updated.' };
	},

	deleteMedia: async ({ request, fetch }) => {
		const formData = await request.formData();
		const mediaId = readFormString(formData, 'media_id');

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.DELETE('/api/v1/admin/media/{media_id}', {
			params: { path: { media_id: mediaId } }
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to delete photo.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return { successMessage: 'Garment photo deleted.' };
	}
};
