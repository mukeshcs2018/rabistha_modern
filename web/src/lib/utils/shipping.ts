import type { ApiSchemas } from '#lib/api/client.ts';

export interface ShippingFormState {
	quote: ApiSchemas['ShippingQuoteResponse'] | null;
	errorMessage: string | null;
	fieldErrors: Record<string, string[] | undefined> | null;
	enteredPincode: string;
}

export interface ParsedBulkPincodeEntry {
	pincode: string;
	city: string | null;
	state: string | null;
	zone_id: string;
	is_serviceable: boolean;
	blocked_reason: string | null;
}

export function formatWeightKgOrGrams(grams: number): string {
	if (grams >= 1000) {
		const kg = grams / 1000;
		const rounded = Math.round(kg * 100) / 100;
		return `${rounded} kg`;
	}
	return `${grams} g`;
}

/**
 * Parses lines in the format:
 *   pincode[,city,state,zone_code[,blocked[,reason]]]
 * Lines starting with `#` or blank lines are skipped. Falls back to `defaultZoneId` when zone_code is omitted.
 */
export function parseBulkPincodeCsv(
	raw: string,
	zoneByCode: ReadonlyMap<string, string>,
	defaultZoneId: string
): { ok: true; entries: ParsedBulkPincodeEntry[] } | { ok: false; message: string } {
	const lines = raw
		.split(/\r?\n/)
		.map((l) => l.trim())
		.filter((l) => l.length > 0 && !l.startsWith('#'));

	if (lines.length === 0) {
		return { ok: false, message: 'Enter at least one 6-digit Indian pincode line.' };
	}
	if (lines.length > 1000) {
		return { ok: false, message: 'Bulk import is limited to 1,000 pincodes per batch.' };
	}

	const entries: ParsedBulkPincodeEntry[] = [];
	for (let i = 0; i < lines.length; i += 1) {
		const line = lines[i] ?? '';
		const parts = line.split(',').map((p) => p.trim());
		const pincode = parts[0] ?? '';
		if (!/^[1-9][0-9]{5}$/.test(pincode)) {
			return {
				ok: false,
				message: `Line ${i + 1}: "${pincode}" is not a valid 6-digit Indian pincode.`
			};
		}

		const city = parts[1] ? parts[1] : null;
		const state = parts[2] ? parts[2] : null;
		const zoneCode = parts[3] ? parts[3].toLowerCase() : '';
		const zoneId = zoneCode ? zoneByCode.get(zoneCode) : defaultZoneId;
		if (!zoneId) {
			return {
				ok: false,
				message: `Line ${i + 1}: unknown zone code "${zoneCode}".`
			};
		}

		const flag = (parts[4] ?? '').toLowerCase();
		const isBlocked = flag === 'blocked' || flag === 'false' || flag === '0';
		const blockedReason = isBlocked && parts[5] ? parts[5] : null;

		entries.push({
			pincode,
			city,
			state,
			zone_id: zoneId,
			is_serviceable: !isBlocked,
			blocked_reason: blockedReason
		});
	}

	return { ok: true, entries };
}

export function readShippingFormState(form: unknown): ShippingFormState {
	if (!form || typeof form !== 'object') {
		return { quote: null, errorMessage: null, fieldErrors: null, enteredPincode: '' };
	}
	const record = form as Record<string, unknown>;
	if (record.action !== 'checkShipping') {
		return { quote: null, errorMessage: null, fieldErrors: null, enteredPincode: '' };
	}
	const quote =
		record.quote && typeof record.quote === 'object'
			? (record.quote as ApiSchemas['ShippingQuoteResponse'])
			: null;
	const errorMessage = typeof record.shippingMessage === 'string' ? record.shippingMessage : null;
	const fieldErrors =
		record.shippingFields && typeof record.shippingFields === 'object'
			? (record.shippingFields as Record<string, string[] | undefined>)
			: null;
	const enteredPincode = typeof record.pincode === 'string' ? record.pincode : '';
	return { quote, errorMessage, fieldErrors, enteredPincode };
}
