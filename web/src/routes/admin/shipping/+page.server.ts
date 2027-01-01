import { error, fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { parseInrInputToPaise } from '#lib/utils/format.ts';
import { parseBulkPincodeCsv } from '#lib/utils/shipping.ts';

function parseOptionalInt(raw: string): number | null {
	if (!raw) return null;
	if (!/^\d+$/.test(raw)) return null;
	const n = Number.parseInt(raw, 10);
	return Number.isSafeInteger(n) ? n : null;
}

export const load: PageServerLoad = async ({ parent, url, fetch }) => {
	const { user } = await parent();
	if (!user.permissions.includes('shipping:read')) {
		error(403, 'You do not have permission to view shipping configuration.');
	}

	const q = url.searchParams.get('q')?.trim() ?? '';
	const zoneId = url.searchParams.get('zone_id')?.trim() ?? '';
	const serviceableParam = url.searchParams.get('serviceable')?.trim() ?? '';

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data,
		error: apiError,
		response
	} = await client.GET('/api/v1/admin/shipping', {
		params: {
			query: {
				...(q ? { q } : {}),
				...(zoneId ? { zone_id: zoneId } : {}),
				...(serviceableParam === 'true'
					? { serviceable: true }
					: serviceableParam === 'false'
						? { serviceable: false }
						: {}),
				limit: 50,
				offset: 0
			}
		}
	});

	if (!response.ok || !data) {
		const parsed = extractApiError(apiError, 'Unable to load shipping settings.');
		return {
			overview: null,
			filters: { q, zoneId, serviceable: serviceableParam },
			canWrite: user.permissions.includes('shipping:write'),
			loadError: parsed.message
		};
	}

	return {
		overview: data,
		filters: { q, zoneId, serviceable: serviceableParam },
		canWrite: user.permissions.includes('shipping:write'),
		loadError: null
	};
};

export const actions: Actions = {
	updateSettings: async ({ request, fetch }) => {
		const data = await request.formData();
		const thresholdRaw = readFormString(data, 'free_shipping_threshold_inr') || '0';
		const thresholdPaise = parseInrInputToPaise(thresholdRaw);
		if (thresholdPaise === null) {
			return fail(422, {
				section: 'settings' as const,
				message: 'Enter a valid free-shipping threshold in INR (e.g., 0 or 2999).',
				fields: { free_shipping_threshold_paise: ['Invalid INR amount'] }
			});
		}

		const divisor = parseOptionalInt(readFormString(data, 'volumetric_divisor'));
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PATCH('/api/v1/admin/shipping/settings', {
			body: {
				origin_pincode: readFormString(data, 'origin_pincode') || null,
				origin_label: readFormString(data, 'origin_label') || null,
				volumetric_divisor: divisor,
				free_shipping_enabled: data.get('free_shipping_enabled') === 'on',
				free_shipping_threshold_paise: thresholdPaise
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update shipping settings.');
			return fail(response.status || 400, {
				section: 'settings' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			section: 'settings' as const,
			successMessage: 'Store shipping settings updated.'
		};
	},

	createZone: async ({ request, fetch }) => {
		const data = await request.formData();
		const basePaise = parseInrInputToPaise(readFormString(data, 'base_500g_inr') || '0');
		const extraPaise = parseInrInputToPaise(readFormString(data, 'extra_500g_inr') || '0');
		const threshStr = readFormString(data, 'free_shipping_threshold_inr');
		const thresholdPaise = threshStr ? parseInrInputToPaise(threshStr) : null;

		if (basePaise === null || extraPaise === null || (threshStr && thresholdPaise === null)) {
			return fail(422, {
				section: 'zones' as const,
				message: 'Check INR rate fields for the new shipping zone.',
				fields: null
			});
		}

		const minDays = parseOptionalInt(readFormString(data, 'min_delivery_days')) ?? 3;
		const maxDays = parseOptionalInt(readFormString(data, 'max_delivery_days')) ?? 5;

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.POST('/api/v1/admin/shipping/zones', {
			body: {
				zone_code: readFormString(data, 'zone_code'),
				zone_name: readFormString(data, 'zone_name'),
				base_500g_paise: basePaise,
				extra_500g_paise: extraPaise,
				free_shipping_threshold_paise: thresholdPaise,
				min_delivery_days: minDays,
				max_delivery_days: maxDays,
				is_active: data.get('is_active') === 'on',
				sort_order: parseOptionalInt(readFormString(data, 'sort_order'))
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to create shipping zone.');
			return fail(response.status || 400, {
				section: 'zones' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			section: 'zones' as const,
			successMessage: 'Shipping zone created.'
		};
	},

	updateZone: async ({ request, fetch }) => {
		const data = await request.formData();
		const id = readFormString(data, 'zone_id');
		const basePaise = parseInrInputToPaise(readFormString(data, 'base_500g_inr') || '0');
		const extraPaise = parseInrInputToPaise(readFormString(data, 'extra_500g_inr') || '0');
		const threshStr = readFormString(data, 'free_shipping_threshold_inr');
		const thresholdPaise = threshStr ? parseInrInputToPaise(threshStr) : null;

		if (
			!id ||
			basePaise === null ||
			extraPaise === null ||
			(threshStr && thresholdPaise === null)
		) {
			return fail(422, {
				section: 'zones' as const,
				message: 'Check INR rate amounts before saving zone.',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PATCH('/api/v1/admin/shipping/zones/{id}', {
			params: { path: { id } },
			body: {
				zone_name: readFormString(data, 'zone_name') || null,
				base_500g_paise: basePaise,
				extra_500g_paise: extraPaise,
				free_shipping_threshold_paise: thresholdPaise,
				clear_free_shipping_threshold: threshStr === '',
				min_delivery_days: parseOptionalInt(readFormString(data, 'min_delivery_days')),
				max_delivery_days: parseOptionalInt(readFormString(data, 'max_delivery_days')),
				is_active: data.get('is_active') === 'on'
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update zone.');
			return fail(response.status || 400, {
				section: 'zones' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			section: 'zones' as const,
			successMessage: 'Shipping zone updated.'
		};
	},

	upsertPincode: async ({ request, fetch }) => {
		const data = await request.formData();
		const pincode = readFormString(data, 'pincode');
		const zoneId = readFormString(data, 'zone_id');
		const baseOverrideStr = readFormString(data, 'base_500g_override_inr');
		const extraOverrideStr = readFormString(data, 'extra_500g_override_inr');
		const baseOverridePaise = baseOverrideStr ? parseInrInputToPaise(baseOverrideStr) : null;
		const extraOverridePaise = extraOverrideStr ? parseInrInputToPaise(extraOverrideStr) : null;

		if (
			(baseOverrideStr && baseOverridePaise === null) ||
			(extraOverrideStr && extraOverridePaise === null)
		) {
			return fail(422, {
				section: 'pincodes' as const,
				message: 'Enter valid INR amounts for pincode overrides.',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PUT(
			'/api/v1/admin/shipping/pincodes/{pincode}',
			{
				params: { path: { pincode } },
				body: {
					city: readFormString(data, 'city') || null,
					state: readFormString(data, 'state') || null,
					zone_id: zoneId,
					is_serviceable: readFormString(data, 'is_serviceable') !== 'false',
					blocked_reason: readFormString(data, 'blocked_reason') || null,
					base_500g_override_paise: baseOverridePaise,
					extra_500g_override_paise: extraOverridePaise,
					delivery_days_override_min: parseOptionalInt(readFormString(data, 'days_min')),
					delivery_days_override_max: parseOptionalInt(readFormString(data, 'days_max'))
				}
			}
		);

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to save pincode rule.');
			return fail(response.status || 400, {
				section: 'pincodes' as const,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			section: 'pincodes' as const,
			successMessage: `Saved shipping rule for pincode ${pincode}.`
		};
	},

	bulkImport: async ({ request, fetch }) => {
		const data = await request.formData();
		const defaultZoneId = readFormString(data, 'default_zone_id');
		const rawEntries = readFormString(data, 'bulk_csv');
		const zoneIndexRaw = readFormString(data, 'zone_map_json');

		const zoneMap = new Map<string, string>();
		try {
			const pairs = JSON.parse(zoneIndexRaw) as Array<[string, string]>;
			for (const [code, id] of pairs) {
				zoneMap.set(code.toLowerCase(), id);
			}
		} catch {
			return fail(400, {
				section: 'pincodes' as const,
				message: 'Zone map metadata missing; reload the page and try again.',
				fields: null
			});
		}

		const parsed = parseBulkPincodeCsv(rawEntries, zoneMap, defaultZoneId);
		if (!parsed.ok) {
			return fail(422, {
				section: 'pincodes' as const,
				message: parsed.message,
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: okData,
			error: apiError,
			response
		} = await client.POST('/api/v1/admin/shipping/pincodes/bulk', {
			body: { entries: parsed.entries }
		});

		if (!response.ok || !okData) {
			const errParsed = extractApiError(apiError, 'Unable to import pincodes.');
			return fail(response.status || 400, {
				section: 'pincodes' as const,
				message: errParsed.message,
				fields: errParsed.fields
			});
		}

		return {
			section: 'pincodes' as const,
			successMessage: `Imported ${okData.imported_count} pincode rule(s).`
		};
	}
};
