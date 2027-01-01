import { error, fail } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError, type ApiSchemas } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';
import { parseInrInputToPaise } from '#lib/utils/format.ts';
import { istDateInputToIso, parsePercentToBps } from '#lib/utils/tax.ts';

function parseShippingTaxMode(raw: string): ApiSchemas['ShippingTaxModeDto'] | null {
	if (
		raw === 'exempt' ||
		raw === 'flat_5' ||
		raw === 'flat_18' ||
		raw === 'match_highest_garment'
	) {
		return raw;
	}
	return null;
}

function parseCustomWorkTaxMode(raw: string): ApiSchemas['CustomWorkTaxModeDto'] | null {
	if (raw === 'included_in_garment' || raw === 'separate_18') {
		return raw;
	}
	return null;
}

export const load: PageServerLoad = async ({ parent, fetch }) => {
	const { user } = await parent();
	if (!user.permissions.includes('tax:read')) {
		error(403, 'You do not have permission to view GST tax configuration.');
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, error: apiError, response } = await client.GET('/api/v1/admin/tax');

	if (!response.ok || !data) {
		const parsed = extractApiError(apiError, 'Unable to load GST tax settings.');
		return {
			overview: null,
			canWrite: user.permissions.includes('tax:write'),
			loadError: parsed.message
		};
	}

	return {
		overview: data,
		canWrite: user.permissions.includes('tax:write'),
		loadError: null
	};
};

export const actions: Actions = {
	updateSettings: async ({ request, fetch }) => {
		const data = await request.formData();
		const shippingTaxMode = parseShippingTaxMode(readFormString(data, 'shipping_tax_mode'));
		const customWorkTaxMode = parseCustomWorkTaxMode(readFormString(data, 'custom_work_tax_mode'));
		if (!shippingTaxMode || !customWorkTaxMode) {
			return fail(422, {
				message: 'Select valid GST treatment modes for shipping and custom work.',
				fields: null
			});
		}

		const gstinRaw = readFormString(data, 'gstin');
		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PATCH('/api/v1/admin/tax/settings', {
			body: {
				legal_name: readFormString(data, 'legal_name'),
				gstin: gstinRaw ? gstinRaw : null,
				registered_address: readFormString(data, 'registered_address'),
				seller_state_code: readFormString(data, 'seller_state_code'),
				default_hsn_code: readFormString(data, 'default_hsn_code'),
				invoice_prefix: readFormString(data, 'invoice_prefix'),
				shipping_tax_mode: shippingTaxMode,
				custom_work_tax_mode: customWorkTaxMode
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update store tax settings.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: 'Store tax profile and GST settings updated.'
		};
	},

	createRule: async ({ request, fetch }) => {
		const data = await request.formData();
		const thresholdPaise = parseInrInputToPaise(readFormString(data, 'threshold_inr'));
		const lowerBps = parsePercentToBps(readFormString(data, 'lower_rate_pct'));
		const upperBps = parsePercentToBps(readFormString(data, 'upper_rate_pct'));
		const effectiveFromIso = istDateInputToIso(readFormString(data, 'effective_from_date'));
		const effToRaw = readFormString(data, 'effective_to_date');
		const effectiveToIso = effToRaw ? istDateInputToIso(effToRaw) : null;

		if (
			thresholdPaise === null ||
			lowerBps === null ||
			upperBps === null ||
			!effectiveFromIso ||
			(effToRaw !== '' && !effectiveToIso)
		) {
			return fail(422, {
				message:
					'Enter valid INR threshold, GST percentages (0–40%), and YYYY-MM-DD effective dates.',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.POST('/api/v1/admin/tax/rules', {
			body: {
				rule_code: readFormString(data, 'rule_code'),
				title: readFormString(data, 'title'),
				hsn_code: readFormString(data, 'hsn_code'),
				threshold_taxable_paise: thresholdPaise,
				lower_rate_bps: lowerBps,
				upper_rate_bps: upperBps,
				effective_from: effectiveFromIso,
				effective_to: effectiveToIso,
				is_active: data.get('is_active') === 'on'
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to create GST tax rule.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: 'GST tax rule created.'
		};
	},

	updateRule: async ({ request, fetch }) => {
		const data = await request.formData();
		const ruleId = readFormString(data, 'rule_id');
		const thresholdPaise = parseInrInputToPaise(readFormString(data, 'threshold_inr'));
		const lowerBps = parsePercentToBps(readFormString(data, 'lower_rate_pct'));
		const upperBps = parsePercentToBps(readFormString(data, 'upper_rate_pct'));
		const effectiveFromIso = istDateInputToIso(readFormString(data, 'effective_from_date'));
		const effToRaw = readFormString(data, 'effective_to_date');
		const effectiveToIso = effToRaw ? istDateInputToIso(effToRaw) : null;

		if (
			!ruleId ||
			thresholdPaise === null ||
			lowerBps === null ||
			upperBps === null ||
			!effectiveFromIso ||
			(effToRaw !== '' && !effectiveToIso)
		) {
			return fail(422, {
				message:
					'Enter valid INR threshold, GST percentages (0–40%), and YYYY-MM-DD effective dates.',
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error: apiError, response } = await client.PATCH('/api/v1/admin/tax/rules/{id}', {
			params: { path: { id: ruleId } },
			body: {
				title: readFormString(data, 'title'),
				hsn_code: readFormString(data, 'hsn_code'),
				threshold_taxable_paise: thresholdPaise,
				lower_rate_bps: lowerBps,
				upper_rate_bps: upperBps,
				effective_from: effectiveFromIso,
				effective_to: effectiveToIso,
				clear_effective_to: effToRaw === '',
				is_active: data.get('is_active') === 'on'
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(apiError, 'Unable to update GST tax rule.');
			return fail(response.status || 400, {
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: 'GST tax rule updated.'
		};
	}
};
