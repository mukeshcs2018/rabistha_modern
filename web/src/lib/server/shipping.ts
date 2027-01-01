import { fail } from '@sveltejs/kit';
import { createApiClient, extractApiError, type ApiSchemas } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

export type ShippingQuote = ApiSchemas['ShippingQuoteResponse'];

export async function checkShippingQuoteAction(request: Request, fetch: typeof globalThis.fetch) {
	const data = await request.formData();
	const pincode = readFormString(data, 'pincode');
	const variantId = readFormString(data, 'variant_id') || null;
	const quantityRaw = Number.parseInt(readFormString(data, 'quantity') || '1', 10);
	const quantity = Number.isFinite(quantityRaw) && quantityRaw > 0 ? quantityRaw : 1;
	const isCustomSize = readFormString(data, 'is_custom_size') === 'true';

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data: quote,
		error: apiError,
		response
	} = await client.POST('/api/v1/shipping/quote', {
		body: {
			pincode,
			...(variantId ? { variant_id: variantId, quantity, is_custom_size: isCustomSize } : {})
		}
	});

	if (!response.ok || !quote) {
		const parsed = extractApiError(apiError, 'Unable to check delivery for this pincode.');
		return fail(response.status || 400, {
			action: 'checkShipping' as const,
			pincode,
			shippingMessage: parsed.message,
			shippingFields: parsed.fields,
			taxPreview: null,
			taxError: null
		});
	}

	let taxPreview: ApiSchemas['TaxPreviewResponse'] | null = null;
	let taxError: string | null = null;
	if (quote.serviceable) {
		const {
			data: taxData,
			error: taxApiError,
			response: taxRes
		} = await client.POST('/api/v1/tax/preview', {
			body: {
				pincode: quote.pincode,
				...(variantId ? { variant_id: variantId, quantity, is_custom_size: isCustomSize } : {})
			}
		});
		if (taxRes.ok && taxData) {
			taxPreview = taxData;
		} else if (!taxRes.ok) {
			taxError = extractApiError(taxApiError, 'Unable to calculate GST breakdown.').message;
		}
	}

	return {
		action: 'checkShipping' as const,
		pincode: quote.pincode,
		quote,
		taxPreview,
		taxError
	};
}
